//! CLI argument definitions, reporting, and dispatch for `agym export` and `agym import`.

use super::crypto::{decrypt_payload, encrypt_payload, resolve_password};
use super::{
    apply_import_bundle, atomic_write_private, collect_accounts_for_export, AccountBundle,
    ExportFilter, ImportAccountOutcome, ImportCounts, BUNDLE_VERSION,
};
use crate::account::store::{
    current_active_email, current_active_email_offline, get_accounts_dir, save_current_account,
};
use crate::quota::clear_quota_cache;
use anyhow::{bail, Context, Result};
use chrono::Utc;
use clap::Args;
use colored::Colorize;
use serde::Serialize;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use zeroize::Zeroizing;

const STDOUT_PATH: &str = "-";

/// CLI arguments for `agym export`.
#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Destination file path for the encrypted bundle (use '-' for stdout)
    #[arg(short = 'o', long)]
    pub output: String,

    /// Export only accounts matching this email substring
    #[arg(long, conflicts_with = "active")]
    pub account: Option<String>,

    /// Export only the currently active account
    #[arg(long, conflicts_with = "account")]
    pub active: bool,

    /// Overwrite the destination file if it already exists
    #[arg(long)]
    pub force: bool,

    /// Preview which accounts would be exported without prompting or writing
    #[arg(long)]
    pub dry_run: bool,

    /// Emit a secret-free JSON summary on stdout (file output only)
    #[arg(long)]
    pub json: bool,

    /// Read the encryption password from the named environment variable
    #[arg(long, value_name = "VAR", conflicts_with = "password_stdin")]
    pub password_env: Option<String>,

    /// Read the encryption password from stdin
    #[arg(long, conflicts_with = "password_env")]
    pub password_stdin: bool,
}

/// CLI arguments for `agym import`.
#[derive(Debug, Args)]
pub struct ImportArgs {
    /// Path to the encrypted bundle file (use '-' for stdin)
    pub input: String,

    /// Replace existing saved accounts when the imported token differs
    #[arg(long)]
    pub overwrite: bool,

    /// Decrypt, validate, and preview actions without writing any files
    #[arg(long)]
    pub dry_run: bool,

    /// Emit a secret-free JSON summary on stdout
    #[arg(long)]
    pub json: bool,

    /// Read the decryption password from the named environment variable
    #[arg(long, value_name = "VAR", conflicts_with = "password_stdin")]
    pub password_env: Option<String>,

    /// Read the decryption password from stdin (cannot be combined with input '-')
    #[arg(long, conflicts_with = "password_env")]
    pub password_stdin: bool,
}

/// Secret-free report produced by `agym import`.
#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    pub input: String,
    pub dry_run: bool,
    pub counts: ImportCounts,
    pub accounts: Vec<ImportAccountOutcome>,
}

/// Secret-free report produced by `agym export`.
#[derive(Debug, Clone, Serialize)]
pub struct ExportReport {
    pub output: String,
    pub dry_run: bool,
    pub encrypted: bool,
    pub would_overwrite: bool,
    pub count: usize,
    pub accounts: Vec<String>,
}

pub(super) fn resolve_active_email_for_export(dry_run: bool, active_only: bool) -> Option<String> {
    if dry_run {
        return active_only.then(current_active_email_offline).flatten();
    }
    save_current_account().or_else(|| active_only.then(current_active_email).flatten())
}

fn print_export_human(report: &ExportReport) {
    if report.dry_run {
        let overwrite_note = if report.would_overwrite {
            " (destination exists; pass --force to overwrite)"
        } else {
            ""
        };
        println!(
            "{} Would export {} encrypted account(s) to {}{}",
            "Dry run:".yellow().bold(),
            report.count,
            report.output.bold(),
            overwrite_note
        );
        for email in &report.accounts {
            println!("  - {email}");
        }
        return;
    }
    println!(
        "{} Exported {} encrypted account(s) to {}",
        "OK".green().bold(),
        report.count,
        report.output.bold()
    );
}

fn emit_export_report(report: &ExportReport, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(report)?);
    } else {
        print_export_human(report);
    }
    Ok(())
}

pub(super) fn print_import_human(report: &ImportReport) {
    let prefix = if report.dry_run {
        "Dry run:".yellow().bold()
    } else {
        "Import complete:".green().bold()
    };
    println!(
        "{prefix} {} created, {} updated, {} unchanged, {} skipped",
        report.counts.created,
        report.counts.updated,
        report.counts.unchanged,
        report.counts.skipped
    );
    for item in &report.accounts {
        println!("  [{:?}] {}", item.action, item.email);
    }
    if report.counts.skipped > 0 {
        eprintln!("Hint: pass --overwrite to replace differing existing accounts.");
    }
}

fn read_import_input(input: &str) -> Result<String> {
    if input == STDOUT_PATH {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .context("Failed to read encrypted bundle from stdin")?;
        return Ok(buf);
    }
    fs::read_to_string(input).with_context(|| format!("Failed to read encrypted bundle '{input}'"))
}

/// Executes `agym export`.
pub fn run_export_cli(args: &ExportArgs) -> Result<()> {
    let to_stdout = args.output == STDOUT_PATH;
    if args.json && to_stdout {
        bail!("--json cannot be used when --output is '-' (stdout)");
    }
    let output_path = Path::new(&args.output);
    let exists = !to_stdout && output_path.exists();
    if !args.dry_run && exists && !args.force {
        bail!(
            "Output file '{}' already exists. Pass --force to overwrite.",
            output_path.display()
        );
    }

    let active_email = resolve_active_email_for_export(args.dry_run, args.active);
    let filter = ExportFilter {
        account_query: args.account.as_deref(),
        active_only: args.active,
        active_email: active_email.as_deref(),
    };
    let accounts = collect_accounts_for_export(&get_accounts_dir(), &filter)?;
    let report = ExportReport {
        output: args.output.clone(),
        dry_run: args.dry_run,
        encrypted: true,
        would_overwrite: exists,
        count: accounts.len(),
        accounts: accounts.iter().map(|a| a.email.clone()).collect(),
    };
    if args.dry_run {
        return emit_export_report(&report, args.json);
    }

    let password = resolve_password(args.password_env.as_deref(), args.password_stdin, true)?;
    let bundle = AccountBundle {
        version: BUNDLE_VERSION,
        exported_at: Utc::now().to_rfc3339(),
        accounts,
    };
    let plaintext = Zeroizing::new(serde_json::to_vec(&bundle)?);
    let encrypted = encrypt_payload(plaintext.as_slice(), &password)?;

    if to_stdout {
        println!("{encrypted}");
        return Ok(());
    }
    atomic_write_private(output_path, encrypted.as_bytes())?;
    emit_export_report(&report, args.json)
}

/// Executes `agym import`.
pub fn run_import_cli(args: &ImportArgs) -> Result<()> {
    if args.input == STDOUT_PATH && args.password_stdin {
        bail!("--password-stdin cannot be used when reading the bundle from '-' (stdin)");
    }
    let raw = read_import_input(&args.input)?;
    let password = resolve_password(args.password_env.as_deref(), args.password_stdin, false)?;
    let plaintext = decrypt_payload(&raw, &password)?;
    let bundle: AccountBundle = serde_json::from_slice(plaintext.as_slice())
        .context("Decrypted payload is not a valid agym account bundle")?;

    let (counts, accounts) =
        apply_import_bundle(&bundle, &get_accounts_dir(), args.overwrite, args.dry_run)?;
    if !args.dry_run && counts.mutates_store() {
        clear_quota_cache();
    }

    let report = ImportReport {
        input: args.input.clone(),
        dry_run: args.dry_run,
        counts,
        accounts,
    };
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_import_human(&report);
    }
    Ok(())
}
