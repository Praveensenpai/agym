//! Headless Linux Secret Service diagnostics and safe self-repair (`agym doctor`).

pub use super::probe::is_missing_login_collection_error;
use super::probe::{
    configured_keyring_name, default_keyring_path, has_persistent_collection, inspect_keyring_file,
    keyrings_dir, KeyringFileStatus,
};
use super::{apply_resolved_dbus_env, current_uid, resolve_dbus_env_for, KEYRING_TOOL_BIN};
use crate::account::store::get_home;
use anyhow::{bail, Context, Result};
use clap::Args;
use colored::Colorize;
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DBUS_TRANSIENT_UNIT: &str = "dbus-:1.2-org.freedesktop.secrets@0.service";
const KEYRING_SYSTEMD_UNIT: &str = "gnome-keyring-daemon.service";
const DBUS_SERVICE_OVERRIDE: &str = "\
[D-BUS Service]\n\
Name=org.freedesktop.secrets\n\
Exec=/usr/bin/gnome-keyring-daemon --start --foreground --components=secrets\n\
SystemdService=gnome-keyring-daemon.service\n";

/// CLI arguments for `agym doctor`.
#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Automatically repair missing or corrupted plaintext Linux keyring state
    #[arg(long)]
    pub fix: bool,

    /// Emit a machine-readable JSON health report
    #[arg(long)]
    pub json: bool,
}

/// Result of a single keyring health check.
#[derive(Debug, Clone, Serialize)]
pub struct DoctorCheck {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
    pub fixed: bool,
}

/// Overall keyring health report.
#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub platform: &'static str,
    pub ok: bool,
    pub checks: Vec<DoctorCheck>,
}

fn dbus_override_path() -> PathBuf {
    get_home().join(".local/share/dbus-1/services/org.freedesktop.secrets.service")
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn write_private_file(path: &Path, content: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create '{}'", parent.display()))?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .with_context(|| format!("Failed to write '{}'", path.display()))?;
    file.write_all(content)?;
    file.sync_all()?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

fn repair_keyring_file(name: &str, status: KeyringFileStatus) -> Result<bool> {
    if !matches!(
        status,
        KeyringFileStatus::Missing | KeyringFileStatus::CorruptPlaintext
    ) {
        return Ok(false);
    }
    let dir = keyrings_dir();
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;

    let path = default_keyring_path(name);
    let now = unix_secs();
    if path.exists() {
        let backup = dir.join(format!("{name}.keyring.corrupt-{now}"));
        fs::copy(&path, &backup)?;
        fs::set_permissions(&backup, fs::Permissions::from_mode(0o600))?;
    }

    let header = format!(
        "[keyring]\ndisplay-name={name}\nctime={now}\nmtime={now}\nlock-on-idle=false\nlock-after=false\n"
    );
    write_private_file(&path, header.as_bytes())?;
    write_private_file(&dir.join("default"), name.as_bytes())?;
    Ok(true)
}

fn install_dbus_override() -> Result<bool> {
    let path = dbus_override_path();
    if fs::read_to_string(&path).ok().as_deref() == Some(DBUS_SERVICE_OVERRIDE) {
        return Ok(false);
    }
    write_private_file(&path, DBUS_SERVICE_OVERRIDE.as_bytes())?;
    Ok(true)
}

fn make_check(name: &'static str, ok: bool, detail: String, fixed: bool) -> DoctorCheck {
    DoctorCheck {
        name,
        ok,
        detail,
        fixed,
    }
}

fn systemctl_user(args: &[&str]) -> bool {
    let mut cmd = Command::new("systemctl");
    cmd.args(["--user"]).args(args);
    apply_resolved_dbus_env(&mut cmd);
    cmd.status().is_ok_and(|s| s.success())
}

fn is_keyring_unit_enabled() -> bool {
    systemctl_user(&["is-enabled", "--quiet", KEYRING_SYSTEMD_UNIT])
}

fn is_transient_daemon_active() -> bool {
    systemctl_user(&["is-active", "--quiet", DBUS_TRANSIENT_UNIT])
}

fn has_collection_live() -> bool {
    let mut cmd = Command::new("busctl");
    cmd.args(["--user", "tree", "org.freedesktop.secrets"]);
    apply_resolved_dbus_env(&mut cmd);
    cmd.output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| has_persistent_collection(&String::from_utf8_lossy(&o.stdout)))
}

fn restart_keyring_service() {
    let _ = systemctl_user(&["stop", DBUS_TRANSIENT_UNIT]);
    let _ = systemctl_user(&["restart", KEYRING_SYSTEMD_UNIT]);
    for _ in 0..10 {
        if has_collection_live() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn check_secret_tool() -> DoctorCheck {
    let mut cmd = Command::new(KEYRING_TOOL_BIN);
    cmd.args(["--help"]);
    apply_resolved_dbus_env(&mut cmd);
    match cmd.output() {
        Ok(_) => make_check(
            "secret_tool",
            true,
            "secret-tool binary is installed".into(),
            false,
        ),
        Err(err) => make_check(
            "secret_tool",
            false,
            format!("secret-tool unavailable: {err}"),
            false,
        ),
    }
}

fn check_dbus_env() -> DoctorCheck {
    let uid = current_uid().unwrap_or(0);
    let xdg_env = std::env::var("XDG_RUNTIME_DIR").ok();
    let dbus_env = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok();
    let runtime = xdg_env
        .clone()
        .unwrap_or_else(|| format!("/run/user/{uid}"));
    let bus_exists = Path::new(&runtime).join("bus").exists();
    let (res_xdg, res_dbus) =
        resolve_dbus_env_for(xdg_env.as_deref(), dbus_env.as_deref(), uid, bus_exists);
    let ok = dbus_env.is_some() || res_dbus.is_some();
    let detail = if let Some(addr) = dbus_env {
        format!("DBUS_SESSION_BUS_ADDRESS={addr}")
    } else if let Some(addr) = res_dbus {
        format!("auto-resolved ({}, {addr})", res_xdg.unwrap_or(runtime))
    } else {
        format!("no D-Bus session bus found at {runtime}/bus")
    };
    make_check("dbus_env", ok, detail, false)
}

fn check_keyring_file(name: &str, fix: bool) -> DoctorCheck {
    let status = inspect_keyring_file(name);
    let repairable = matches!(
        status,
        KeyringFileStatus::Missing | KeyringFileStatus::CorruptPlaintext
    );
    let fixed = fix && repairable && repair_keyring_file(name, status).unwrap_or(false);
    let after = if fixed {
        inspect_keyring_file(name)
    } else {
        status
    };
    let ok = matches!(
        after,
        KeyringFileStatus::ValidPlaintext | KeyringFileStatus::EncryptedBinary
    );
    make_check(
        "default_keyring_file",
        ok,
        format!("{name}.keyring: {after:?}"),
        fixed,
    )
}

fn check_dbus_override(unit_enabled: bool, dup_active: bool, fix: bool) -> DoctorCheck {
    let path = dbus_override_path();
    let matches = fs::read_to_string(&path).ok().as_deref() == Some(DBUS_SERVICE_OVERRIDE);
    if !unit_enabled && !dup_active && !matches {
        return make_check(
            "dbus_systemd_override",
            true,
            "not needed (no competing systemd unit enabled)".into(),
            false,
        );
    }
    let fixed = !matches && fix && install_dbus_override().unwrap_or(false);
    let ok = matches || fixed;
    let detail = if ok {
        format!("{} delegates to {KEYRING_SYSTEMD_UNIT}", path.display())
    } else {
        format!("missing user override at {}", path.display())
    };
    make_check("dbus_systemd_override", ok, detail, fixed)
}

/// Safely repairs a missing/broken plaintext default keyring and restarts `gnome-keyring-daemon`.
pub(super) fn auto_repair_login_collection() -> bool {
    let name = configured_keyring_name();
    let status = inspect_keyring_file(&name);
    if matches!(
        status,
        KeyringFileStatus::EncryptedBinary | KeyringFileStatus::Unknown
    ) {
        return false;
    }
    if status != KeyringFileStatus::ValidPlaintext && repair_keyring_file(&name, status).is_err() {
        return false;
    }
    if is_keyring_unit_enabled() || is_transient_daemon_active() {
        let _ = install_dbus_override();
    }
    restart_keyring_service();
    has_collection_live()
}

/// Runs Linux Secret Service diagnostics and optional repairs.
pub fn run_doctor(fix: bool) -> DoctorReport {
    let name = configured_keyring_name();
    let unit_enabled = is_keyring_unit_enabled();
    let dup_before = is_transient_daemon_active();
    let col_before = has_collection_live();

    let c_tool = check_secret_tool();
    let c_env = check_dbus_env();
    let c_file = check_keyring_file(&name, fix);
    let c_override = check_dbus_override(unit_enabled, dup_before, fix);

    let needs_restart = fix && (c_file.fixed || c_override.fixed || dup_before || !col_before);
    if needs_restart {
        restart_keyring_service();
    }
    let dup_after = is_transient_daemon_active();
    let col_after = has_collection_live();

    let c_dup = make_check(
        "single_keyring_daemon",
        !dup_after,
        if dup_after {
            format!("transient {DBUS_TRANSIENT_UNIT} running alongside {KEYRING_SYSTEMD_UNIT}")
        } else {
            "no duplicate transient daemon active".into()
        },
        needs_restart && dup_before && !dup_after,
    );
    let c_col = make_check(
        "default_collection",
        col_after,
        if col_after {
            "persistent Secret Service collection is available".into()
        } else {
            "no persistent Secret Service collection found".into()
        },
        needs_restart && !col_before && col_after,
    );
    let checks = vec![c_tool, c_env, c_file, c_override, c_dup, c_col];
    DoctorReport {
        platform: "linux",
        ok: checks.iter().all(|c| c.ok),
        checks,
    }
}

fn check_tag(check: &DoctorCheck) -> colored::ColoredString {
    if !check.ok {
        return "FAIL".red().bold();
    }
    if check.fixed {
        return "FIXED".cyan().bold();
    }
    "OK".green().bold()
}

/// CLI entrypoint for `agym doctor`.
pub fn run_doctor_cli(args: &DoctorArgs) -> Result<()> {
    let report = run_doctor(args.fix);
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        for check in &report.checks {
            println!("[{}] {:<24} {}", check_tag(check), check.name, check.detail);
        }
        if !report.ok && !args.fix {
            eprintln!("Hint: run `agym doctor --fix` to repair headless Linux keyring issues.");
        }
    }
    if !report.ok {
        bail!("Keyring health check failed");
    }
    Ok(())
}

#[cfg(test)]
#[path = "linux_doctor_tests.rs"]
mod tests;
