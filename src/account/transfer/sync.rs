//! Zero-password direct SSH account sync (`agym push` and `agym pull`).
//!
//! Reuses the Argon2id + ChaCha20-Poly1305 encrypted bundle format with a random
//! 32-byte ephemeral passphrase held only in memory and passed over stdin.

use super::cli::{print_import_human, resolve_active_email_for_export, ExportReport, ImportReport};
use super::crypto::{decrypt_payload, encrypt_payload, random_bytes};
use super::{
    apply_import_bundle, collect_accounts_for_export, AccountBundle, ExportFilter, BUNDLE_VERSION,
};
use crate::account::store::get_accounts_dir;
use crate::quota::clear_quota_cache;
use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::Utc;
use clap::Args;
use colored::Colorize;
use std::io::Write;
use std::process::{Command, Output, Stdio};
use zeroize::Zeroizing;

const MAX_TARGET_LEN: usize = 256;
const MAX_REMOTE_BIN_LEN: usize = 256;

/// CLI arguments for `agym push` and `agym pull`.
#[derive(Debug, Args)]
pub struct SyncArgs {
    /// SSH destination or source (e.g. `user@host`)
    pub target: String,

    /// Sync only accounts matching this email substring
    #[arg(long, conflicts_with = "active")]
    pub account: Option<String>,

    /// Sync only the currently active account
    #[arg(long, conflicts_with = "account")]
    pub active: bool,

    /// Replace existing saved accounts when the synced token differs
    #[arg(long)]
    pub overwrite: bool,

    /// Preview actions without writing any account files
    #[arg(long)]
    pub dry_run: bool,

    /// Emit a secret-free JSON summary on stdout
    #[arg(long)]
    pub json: bool,

    /// Explicit path to `agym` on the remote host (auto-detected by default)
    #[arg(long, value_name = "PATH")]
    pub remote_bin: Option<String>,
}

impl SyncArgs {
    /// Builds default sync options targeting `target` (used by TUI modals).
    pub fn simple(target: String) -> Self {
        Self {
            target,
            account: None,
            active: false,
            overwrite: false,
            dry_run: false,
            json: false,
            remote_bin: None,
        }
    }
}

/// Validates an SSH target string against option injection and shell metacharacters.
pub fn validate_ssh_target(target: &str) -> Result<()> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_TARGET_LEN || trimmed != target {
        bail!("Invalid SSH target '{target}'");
    }
    if trimmed.starts_with('-') {
        bail!("SSH target '{target}' must not start with '-'");
    }
    if trimmed.chars().filter(|&c| c == '@').count() > 1 {
        bail!("Invalid SSH target '{target}': expected [user@]host");
    }
    let valid_chars = trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@' | ':'));
    if !valid_chars || trimmed.ends_with('@') || trimmed.starts_with('@') {
        bail!("Invalid characters in SSH target '{target}'");
    }
    Ok(())
}

/// Validates an explicit remote `agym` binary path before interpolating into a POSIX script.
pub fn validate_remote_bin(bin: &str) -> Result<()> {
    if bin.is_empty() || bin.len() > MAX_REMOTE_BIN_LEN || bin.starts_with('-') {
        bail!("Invalid remote binary path '{bin}'");
    }
    let valid = bin
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '~' | '-'));
    if !valid {
        bail!("Invalid characters in remote binary path '{bin}'");
    }
    Ok(())
}

fn ephemeral_passphrase() -> Result<Zeroizing<String>> {
    let raw = random_bytes::<32>()?;
    Ok(Zeroizing::new(STANDARD.encode(raw)))
}

fn remote_bin_snippet(remote_bin: Option<&str>) -> Result<String> {
    match remote_bin {
        Some(bin) => {
            validate_remote_bin(bin)?;
            Ok(format!(
                "bin='{bin}'\n[ -x \"$bin\" ] || {{ echo \"Remote agym binary not executable: $bin\" >&2; exit 127; }}"
            ))
        }
        None => Ok(
            "bin=\"$(command -v agym || true)\"\n\
             [ -n \"$bin\" ] || bin=\"$HOME/.local/bin/agym\"\n\
             [ -x \"$bin\" ] || { echo \"agym not found on remote host (checked PATH and ~/.local/bin/agym)\" >&2; exit 127; }"
                .to_string(),
        ),
    }
}

fn build_push_script(args: &SyncArgs) -> Result<String> {
    let resolve = remote_bin_snippet(args.remote_bin.as_deref())?;
    let overwrite_flag = if args.overwrite { " --overwrite" } else { "" };
    Ok(format!(
        "set -eu\n\
         {resolve}\n\
         d=\"$(mktemp -d \"${{TMPDIR:-/tmp}}/agym-sync-XXXXXX\")\"\n\
         trap 'rm -rf \"$d\"' EXIT\n\
         chmod 700 \"$d\"\n\
         umask 077\n\
         IFS= read -r pw\n\
         cat > \"$d/bundle.agym\"\n\
         printf '%s\\n' \"$pw\" | \"$bin\" import \"$d/bundle.agym\" --password-stdin{overwrite_flag} --json"
    ))
}

fn build_pull_script(args: &SyncArgs) -> Result<String> {
    let resolve = remote_bin_snippet(args.remote_bin.as_deref())?;
    let filter_flags = if args.active {
        " --active".to_string()
    } else if let Some(ref query) = args.account {
        let escaped = query.replace('\'', "'\"'\"'");
        format!(" --account '{escaped}'")
    } else {
        String::new()
    };
    Ok(format!(
        "set -eu\n\
         {resolve}\n\
         d=\"$(mktemp -d \"${{TMPDIR:-/tmp}}/agym-sync-XXXXXX\")\"\n\
         trap 'rm -rf \"$d\"' EXIT\n\
         chmod 700 \"$d\"\n\
         umask 077\n\
         IFS= read -r pw\n\
         printf '%s\\n' \"$pw\" | \"$bin\" export -o \"$d/bundle.agym\" --password-stdin{filter_flags} >/dev/null\n\
         cat \"$d/bundle.agym\""
    ))
}

fn run_ssh_framed(target: &str, script: &str, payload: &[u8]) -> Result<Output> {
    let mut child = Command::new("ssh")
        .args([target, script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Failed to spawn 'ssh' (is OpenSSH installed?)")?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(payload)
            .context("Failed to stream encrypted sync payload to ssh")?;
    }

    child
        .wait_with_output()
        .context("Failed waiting for ssh sync process")
}

fn check_ssh_output(output: Output, action: &str, target: &str) -> Result<String> {
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        if detail.is_empty() {
            bail!(
                "SSH {action} with '{target}' failed (exit {})",
                output.status
            );
        }
        bail!("SSH {action} with '{target}' failed: {detail}");
    }
    String::from_utf8(output.stdout)
        .map_err(|e| anyhow!("Invalid UTF-8 received from '{target}': {e}"))
}

fn build_framed_stdin(pw: &str, body: Option<&str>) -> Zeroizing<Vec<u8>> {
    let extra = body.map_or(0, str::len);
    let mut framed = Zeroizing::new(Vec::with_capacity(pw.len() + 1 + extra));
    framed.extend_from_slice(pw.as_bytes());
    framed.push(b'\n');
    if let Some(content) = body {
        framed.extend_from_slice(content.as_bytes());
    }
    framed
}

fn emit_push_dry_run(args: &SyncArgs, accounts: &[super::ExportedAccount]) -> Result<String> {
    let report = ExportReport {
        output: format!("ssh://{}", args.target),
        dry_run: true,
        encrypted: true,
        would_overwrite: args.overwrite,
        count: accounts.len(),
        accounts: accounts.iter().map(|a| a.email.clone()).collect(),
    };
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "{} Would push {} account(s) to {}",
            "Dry run:".yellow().bold(),
            report.count,
            args.target.bold()
        );
        for email in &report.accounts {
            println!("  - {email}");
        }
    }
    Ok(format!(
        "Dry run: {} account(s) for {}",
        report.count, args.target
    ))
}

fn format_push_result(args: &SyncArgs, stdout: &str) -> Result<String> {
    let report: serde_json::Value = serde_json::from_str(stdout.trim())
        .context("Remote agym returned unexpected push report JSON")?;
    let created = report["counts"]["created"].as_u64().unwrap_or(0);
    let updated = report["counts"]["updated"].as_u64().unwrap_or(0);
    let unchanged = report["counts"]["unchanged"].as_u64().unwrap_or(0);
    let skipped = report["counts"]["skipped"].as_u64().unwrap_or(0);
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "{} Pushed to {}: {} created, {} updated, {} unchanged, {} skipped",
            "OK".green().bold(),
            args.target.bold(),
            created,
            updated,
            unchanged,
            skipped
        );
    }
    Ok(format!(
        "Pushed to {}: {created} created, {updated} updated, {unchanged} unchanged, {skipped} skipped",
        args.target
    ))
}

/// Pushes encrypted accounts directly to `target` over SSH with an ephemeral passphrase.
pub fn run_push(args: &SyncArgs) -> Result<String> {
    validate_ssh_target(&args.target)?;
    let active_email = resolve_active_email_for_export(args.dry_run, args.active);
    let filter = ExportFilter {
        account_query: args.account.as_deref(),
        active_only: args.active,
        active_email: active_email.as_deref(),
    };
    let accounts = collect_accounts_for_export(&get_accounts_dir(), &filter)?;
    if args.dry_run {
        return emit_push_dry_run(args, &accounts);
    }

    let script = build_push_script(args)?;
    let pw = ephemeral_passphrase()?;
    let bundle = AccountBundle {
        version: BUNDLE_VERSION,
        exported_at: Utc::now().to_rfc3339(),
        accounts,
    };
    let plaintext = Zeroizing::new(serde_json::to_vec(&bundle)?);
    let encrypted = encrypt_payload(plaintext.as_slice(), &pw)?;
    let framed = build_framed_stdin(&pw, Some(&encrypted));
    let output = run_ssh_framed(&args.target, &script, framed.as_slice())?;
    let stdout = check_ssh_output(output, "push", &args.target)?;
    format_push_result(args, &stdout)
}

/// Pulls encrypted accounts directly from `target` over SSH with an ephemeral passphrase.
pub fn run_pull(args: &SyncArgs) -> Result<String> {
    validate_ssh_target(&args.target)?;
    let script = build_pull_script(args)?;
    let pw = ephemeral_passphrase()?;
    let framed = build_framed_stdin(&pw, None);
    let output = run_ssh_framed(&args.target, &script, framed.as_slice())?;
    let encrypted = check_ssh_output(output, "pull", &args.target)?;

    let plaintext = decrypt_payload(&encrypted, &pw)?;
    let bundle: AccountBundle = serde_json::from_slice(plaintext.as_slice())
        .context("Decrypted payload from remote host is not a valid agym bundle")?;
    let (counts, accounts) =
        apply_import_bundle(&bundle, &get_accounts_dir(), args.overwrite, args.dry_run)?;
    if !args.dry_run && counts.mutates_store() {
        clear_quota_cache();
    }

    let report = ImportReport {
        input: format!("ssh://{}", args.target),
        dry_run: args.dry_run,
        counts: counts.clone(),
        accounts,
    };
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_import_human(&report);
    }
    Ok(format!(
        "Pulled from {}: {} created, {} updated, {} unchanged, {} skipped",
        args.target, counts.created, counts.updated, counts.unchanged, counts.skipped
    ))
}

/// CLI entrypoint for `agym push`.
pub fn run_push_cli(args: &SyncArgs) -> Result<()> {
    run_push(args).map(|_| ())
}

/// CLI entrypoint for `agym pull`.
pub fn run_pull_cli(args: &SyncArgs) -> Result<()> {
    run_pull(args).map(|_| ())
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
