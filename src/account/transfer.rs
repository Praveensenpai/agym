//! Encrypted export and import of saved Antigravity account credentials.
//!
//! Exports only `<email>.json` credential files from `~/.gemini-accounts/` (excluding
//! dotfiles such as quota cache and update state, and excluding `~/.gemini-profiles/`).

mod cli;
pub mod crypto;
mod sync;

pub use cli::{run_export_cli, run_import_cli, ExportArgs, ImportArgs};
pub use sync::{run_pull, run_pull_cli, run_push, run_push_cli, SyncArgs};

use super::store::JSON_EXTENSION;
use anyhow::{bail, Context, Result};
use crypto::random_bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use zeroize::Zeroizing;

/// Schema version for the decrypted inner account bundle payload.
pub const BUNDLE_VERSION: u32 = 1;
const MAX_EMAIL_LEN: usize = 254;
const PRIVATE_FILE_MODE: u32 = 0o600;

/// Decrypted account entry inside an `agym` export bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedAccount {
    pub email: String,
    pub token: Value,
}

/// Decrypted payload serialized inside the encrypted envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountBundle {
    pub version: u32,
    pub exported_at: String,
    pub accounts: Vec<ExportedAccount>,
}

/// Action taken (or planned under `--dry-run`) for a single account during import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportAction {
    Create,
    Update,
    Unchanged,
    Skip,
}

/// Secret-free summary row for a single imported account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportAccountOutcome {
    pub email: String,
    pub action: ImportAction,
}

/// Counts of import actions across all accounts in a bundle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportCounts {
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub skipped: usize,
}

impl ImportCounts {
    fn record(&mut self, action: ImportAction) {
        match action {
            ImportAction::Create => self.created += 1,
            ImportAction::Update => self.updated += 1,
            ImportAction::Unchanged => self.unchanged += 1,
            ImportAction::Skip => self.skipped += 1,
        }
    }

    pub(crate) fn mutates_store(&self) -> bool {
        self.created > 0 || self.updated > 0
    }
}

/// Options controlling which accounts are loaded for export.
pub struct ExportFilter<'a> {
    pub account_query: Option<&'a str>,
    pub active_only: bool,
    pub active_email: Option<&'a str>,
}

/// Validates an account email so it cannot perform path traversal or collide with dotfiles.
pub fn validate_account_email(email: &str) -> Result<()> {
    if email.is_empty() || email.len() > MAX_EMAIL_LEN || email != email.trim() {
        bail!("Invalid account email '{email}'");
    }
    if email.starts_with('.') || email.contains("..") {
        bail!("Unsafe account email '{email}'");
    }
    let has_forbidden = email
        .chars()
        .any(|c| c == '/' || c == '\\' || c == '\0' || c.is_whitespace() || c.is_control());
    if has_forbidden {
        bail!("Invalid characters in account email '{email}'");
    }
    let mut parts = email.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        bail!("Invalid account email format '{email}'");
    };
    if local.is_empty() || domain.is_empty() {
        bail!("Invalid account email format '{email}'");
    }
    Ok(())
}

fn read_account_file(path: &Path, filter: &ExportFilter<'_>) -> Result<Option<ExportedAccount>> {
    if path.extension() != Some(std::ffi::OsStr::new(JSON_EXTENSION)) {
        return Ok(None);
    }
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return Ok(None);
    };
    if stem.starts_with('.') || !matches_export_filter(stem, filter) {
        return Ok(None);
    }
    let raw = fs::read_to_string(path)
        .with_context(|| format!("Failed to read credential file for '{stem}'"))?;
    let token: Value = serde_json::from_str(&raw)
        .with_context(|| format!("Invalid JSON in credential file for '{stem}'"))?;
    if !token.is_object() {
        bail!("Credential payload for '{stem}' must be a JSON object");
    }
    Ok(Some(ExportedAccount {
        email: stem.to_string(),
        token,
    }))
}

/// Loads saved account JSON payloads from `acc_dir`, sorted deterministically by email.
pub fn collect_accounts_for_export(
    acc_dir: &Path,
    filter: &ExportFilter<'_>,
) -> Result<Vec<ExportedAccount>> {
    if !acc_dir.exists() {
        bail!("No matching accounts found to export");
    }
    let mut accounts = Vec::new();
    for entry in fs::read_dir(acc_dir).context("Failed to read accounts directory")? {
        let entry = entry?;
        if let Some(account) = read_account_file(&entry.path(), filter)? {
            accounts.push(account);
        }
    }
    accounts.sort_by(|a, b| a.email.cmp(&b.email));
    if accounts.is_empty() {
        bail!("No matching accounts found to export");
    }
    Ok(accounts)
}

fn matches_export_filter(email: &str, filter: &ExportFilter<'_>) -> bool {
    if filter.active_only {
        return filter
            .active_email
            .is_some_and(|active| active.eq_ignore_ascii_case(email));
    }
    if let Some(query) = filter.account_query {
        let q = query.trim().to_lowercase();
        return email.to_lowercase().contains(&q);
    }
    true
}

/// Validates a decrypted `AccountBundle` before any files are written.
pub fn validate_bundle(bundle: &AccountBundle) -> Result<()> {
    if bundle.version != BUNDLE_VERSION {
        bail!(
            "Unsupported account bundle version {} (expected {BUNDLE_VERSION})",
            bundle.version
        );
    }
    if bundle.accounts.is_empty() {
        bail!("Encrypted bundle contains no accounts");
    }
    let mut seen = HashSet::with_capacity(bundle.accounts.len());
    for acc in &bundle.accounts {
        validate_account_email(&acc.email)?;
        if !seen.insert(acc.email.to_lowercase()) {
            bail!("Duplicate account '{}' in encrypted bundle", acc.email);
        }
        if !acc.token.is_object() {
            bail!("Token payload for '{}' must be a JSON object", acc.email);
        }
    }
    Ok(())
}

/// Atomically writes `bytes` to `target` with `0600` permissions via a temp file in the same dir.
pub fn atomic_write_private(target: &Path, bytes: &[u8]) -> Result<()> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create directory '{}'", parent.display()))?;

    let suffix = random_bytes::<8>()?;
    let hex: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
    let tmp_path = parent.join(format!(".agym-tmp-{hex}"));

    let write_res = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE_MODE)
            .open(&tmp_path)
            .with_context(|| format!("Failed to create temp file '{}'", tmp_path.display()))?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, target)
            .with_context(|| format!("Failed to move temp file to '{}'", target.display()))?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
}

fn plan_import_action(target_path: &Path, incoming: &Value, overwrite: bool) -> ImportAction {
    if !target_path.exists() {
        return ImportAction::Create;
    }
    let existing = fs::read_to_string(target_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
    if existing.as_ref() == Some(incoming) {
        return ImportAction::Unchanged;
    }
    if overwrite {
        ImportAction::Update
    } else {
        ImportAction::Skip
    }
}

/// Applies a validated `AccountBundle` into `acc_dir`, optionally in dry-run mode.
pub fn apply_import_bundle(
    bundle: &AccountBundle,
    acc_dir: &Path,
    overwrite: bool,
    dry_run: bool,
) -> Result<(ImportCounts, Vec<ImportAccountOutcome>)> {
    validate_bundle(bundle)?;
    let mut counts = ImportCounts::default();
    let mut outcomes = Vec::with_capacity(bundle.accounts.len());
    let mut sorted: Vec<&ExportedAccount> = bundle.accounts.iter().collect();
    sorted.sort_by(|a, b| a.email.cmp(&b.email));

    for acc in sorted {
        let target_path = acc_dir.join(format!("{}.json", acc.email));
        let action = plan_import_action(&target_path, &acc.token, overwrite);
        if !dry_run && matches!(action, ImportAction::Create | ImportAction::Update) {
            let bytes = Zeroizing::new(serde_json::to_vec(&acc.token)?);
            atomic_write_private(&target_path, bytes.as_slice())?;
        }
        counts.record(action);
        outcomes.push(ImportAccountOutcome {
            email: acc.email.clone(),
            action,
        });
    }
    Ok((counts, outcomes))
}

#[cfg(test)]
#[path = "transfer/tests.rs"]
mod tests;
