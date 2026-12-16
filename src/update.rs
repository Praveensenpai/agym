//! Self-update engine, GitHub release discovery, and 24-hour TUI check persistence.

use crate::account::store::get_accounts_dir;
use anyhow::{anyhow, bail, Context, Result};
use colored::Colorize;
use inquire::Confirm;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// GitHub repository slug hosting `agym` releases.
pub const REPO_SLUG: &str = "Praveensenpai/agym";

/// GitHub Releases API endpoint for the latest published release.
pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Praveensenpai/agym/releases/latest";

/// Minimum interval (24 hours) between automatic background update checks.
pub const UPDATE_CHECK_INTERVAL_SECS: u64 = 86_400;

const STATE_FILE_NAME: &str = ".update_state.json";
const API_TIMEOUT_SECS: u64 = 8;
const DOWNLOAD_TIMEOUT_SECS: u64 = 120;

/// Persistent state for throttling and suppressing TUI background update checks.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct UpdateState {
    /// Unix timestamp (seconds) of the last successful GitHub release check.
    #[serde(default)]
    pub last_checked_at: u64,
    /// Whether the user permanently dismissed TUI update notifications.
    #[serde(default)]
    pub ignored_forever: bool,
}

/// Metadata for a candidate GitHub release matching the current platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Normalized semantic version without leading `v` (e.g. `"0.0.14"`).
    pub version: String,
    /// Original GitHub tag name (e.g. `"v0.0.14"`).
    pub tag_name: String,
    /// Direct download URL for the platform `.tar.gz` release archive.
    pub download_url: String,
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Returns the compiled application version (`CARGO_PKG_VERSION`).
#[must_use]
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Parses a semantic version string (with optional `v` prefix) into `(major, minor, patch)`.
#[must_use]
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns `true` when `candidate` represents a strictly higher semantic version than `current`.
#[must_use]
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Resolves the GitHub release archive filename for a given OS and CPU architecture.
pub fn platform_asset_name_for(os: &str, arch: &str) -> Result<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Ok("agym-linux-x86_64.tar.gz"),
        ("macos", "aarch64") => Ok("agym-macos-arm64.tar.gz"),
        ("macos", "x86_64") => Ok("agym-macos-x86_64.tar.gz"),
        _ => bail!("Unsupported platform '{os}/{arch}' for self-update"),
    }
}

/// Returns the default path to `.update_state.json`.
#[must_use]
pub fn get_update_state_path() -> PathBuf {
    get_accounts_dir().join(STATE_FILE_NAME)
}

/// Loads persisted update state from `path`, returning defaults when absent or invalid.
#[must_use]
pub fn load_update_state_from(path: &Path) -> UpdateState {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Persists `state` as pretty JSON to `path`.
pub fn save_update_state_to(path: &Path, state: &UpdateState) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(state)?;
    fs::write(path, body)?;
    Ok(())
}

/// Returns `true` when an automatic background check should run at `now`.
#[must_use]
pub fn should_check_for_update(state: &UpdateState, now: u64) -> bool {
    !state.ignored_forever
        && now.saturating_sub(state.last_checked_at) >= UPDATE_CHECK_INTERVAL_SECS
}

/// Marks update popups as permanently ignored in `.update_state.json`.
pub fn mark_ignored_forever() -> Result<()> {
    let path = get_update_state_path();
    let mut state = load_update_state_from(&path);
    state.ignored_forever = true;
    save_update_state_to(&path, &state)
}

/// Extracts `ReleaseInfo` for `asset_name` from a GitHub latest-release JSON payload.
pub fn parse_release_json(val: &Value, asset_name: &str) -> Result<ReleaseInfo> {
    let tag_name = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("GitHub release response missing tag_name"))?
        .to_string();

    let version = tag_name.trim_start_matches(['v', 'V']).to_string();
    let asset_url = val
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| {
            assets.iter().find_map(|asset| {
                let name = asset.get("name").and_then(|n| n.as_str())?;
                if name == asset_name {
                    asset
                        .get("browser_download_url")
                        .and_then(|u| u.as_str())
                        .map(ToString::to_string)
                } else {
                    None
                }
            })
        })
        .unwrap_or_else(|| {
            format!("https://github.com/{REPO_SLUG}/releases/download/{tag_name}/{asset_name}")
        });

    Ok(ReleaseInfo {
        version,
        tag_name,
        download_url: asset_url,
    })
}

fn build_http_client(timeout_secs: u64) -> Result<Client> {
    Ok(Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(format!("agym/{}", current_version()))
        .build()?)
}

/// Queries GitHub Releases for the latest `agym` version and matching archive URL.
pub fn fetch_latest_release() -> Result<ReleaseInfo> {
    let asset_name = platform_asset_name_for(std::env::consts::OS, std::env::consts::ARCH)?;
    let client = build_http_client(API_TIMEOUT_SECS)?;
    let resp = client
        .get(GITHUB_LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .context("Failed to contact GitHub Releases API")?
        .error_for_status()
        .context("GitHub Releases API returned an error status")?;
    let val: Value = resp
        .json()
        .context("Invalid JSON from GitHub Releases API")?;
    parse_release_json(&val, asset_name)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Checks for a newer release at most once every 24 hours unless permanently ignored.
pub fn check_update_if_due() -> Option<ReleaseInfo> {
    let path = get_update_state_path();
    let mut state = load_update_state_from(&path);
    let now = unix_now();
    if !should_check_for_update(&state, now) {
        return None;
    }

    let release = fetch_latest_release().ok()?;
    state.last_checked_at = now;
    let _ = save_update_state_to(&path, &state);

    is_newer_version(current_version(), &release.version).then_some(release)
}

/// Downloads `release`, extracts the `agym` binary, and atomically replaces `target_exe`.
pub fn install_release_to(release: &ReleaseInfo, target_exe: &Path) -> Result<()> {
    let client = build_http_client(DOWNLOAD_TIMEOUT_SECS)?;
    let resp = client
        .get(&release.download_url)
        .send()
        .with_context(|| format!("Failed to download {}", release.download_url))?
        .error_for_status()
        .with_context(|| format!("Download returned error for {}", release.download_url))?;
    let bytes = resp
        .bytes()
        .context("Failed to read release archive bytes")?;
    if bytes.is_empty() {
        bail!("Downloaded release archive is empty");
    }

    let tmp_dir = std::env::temp_dir().join(format!("agym_update_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir)?;
    let _guard = TempDirGuard(tmp_dir.clone());

    let archive_path = tmp_dir.join("agym.tar.gz");
    fs::write(&archive_path, &bytes)?;

    let status = Command::new("tar")
        .args(["-xzf"])
        .arg(&archive_path)
        .arg("-C")
        .arg(&tmp_dir)
        .status()
        .context("Failed to execute tar to extract release archive")?;
    if !status.success() {
        bail!("tar exited with status {status}");
    }

    let extracted = tmp_dir.join("agym");
    if !extracted.is_file() {
        bail!("Extracted archive does not contain 'agym' binary");
    }

    replace_executable(&extracted, target_exe)
}

fn replace_executable(src_bin: &Path, target_exe: &Path) -> Result<()> {
    let parent = target_exe
        .parent()
        .ok_or_else(|| anyhow!("Target executable has no parent directory"))?;
    fs::create_dir_all(parent)?;

    let staged = parent.join(format!(".agym.update.{}", std::process::id()));
    let data = fs::read(src_bin)?;
    {
        let mut f = fs::File::create(&staged)?;
        f.write_all(&data)?;
        f.sync_all()?;
    }

    let mut perms = fs::metadata(&staged)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&staged, perms)?;

    if let Err(err) = fs::rename(&staged, target_exe) {
        let _ = fs::remove_file(&staged);
        return Err(err).with_context(|| format!("Failed to replace {}", target_exe.display()));
    }
    Ok(())
}

/// Downloads and installs `release` over the currently running `agym` executable.
pub fn perform_update(release: &ReleaseInfo) -> Result<()> {
    let current_exe = std::env::current_exe()
        .and_then(|p| p.canonicalize().or(Ok(p)))
        .context("Failed to locate current agym executable")?;

    println!(
        "{} Downloading agym v{}...",
        "⏳".yellow(),
        release.version.cyan().bold()
    );
    install_release_to(release, &current_exe)?;

    println!(
        "{} Updated agym from v{} to v{} ({})",
        "✔".green().bold(),
        current_version(),
        release.version.green().bold(),
        current_exe.display()
    );
    Ok(())
}

/// Runs the interactive `agym update` CLI workflow.
pub fn run_update_cli(auto_yes: bool) -> Result<()> {
    println!("{}", "⏳ Checking for agym updates...".yellow());
    let release = fetch_latest_release()?;
    let current = current_version();

    if !is_newer_version(current, &release.version) {
        println!(
            "{} agym is already up to date (v{}).",
            "✔".green().bold(),
            current.cyan()
        );
        return Ok(());
    }

    let confirmed = if auto_yes {
        true
    } else {
        Confirm::new(&format!(
            "New update available. Do you want to update from v{current} to v{}?",
            release.version
        ))
        .with_default(false)
        .prompt()
        .unwrap_or(false)
    };

    if confirmed {
        perform_update(&release)
    } else {
        println!("Update cancelled.");
        Ok(())
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
