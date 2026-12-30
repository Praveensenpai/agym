//! Linux Secret Service backend implemented through `secret-tool`.

use super::{
    normalize_keyring_secret, KEYRING_SERVICE_KEY, KEYRING_SERVICE_VAL, KEYRING_USER_KEY,
    KEYRING_USER_VAL,
};
use anyhow::{bail, Result};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use zeroize::Zeroizing;

#[path = "linux_doctor.rs"]
mod doctor;
#[path = "linux_probe.rs"]
mod probe;
pub use doctor::{run_doctor_cli, DoctorArgs};

/// Binary executable provided by libsecret.
pub const KEYRING_TOOL_BIN: &str = "secret-tool";
/// Subcommand for querying secrets.
pub const KEYRING_CMD_LOOKUP: &str = "lookup";
/// Subcommand for storing secrets.
pub const KEYRING_CMD_STORE: &str = "store";
/// Subcommand for clearing secrets.
pub const KEYRING_CMD_CLEAR: &str = "clear";
/// Label argument expected by `secret-tool store`.
pub const KEYRING_LABEL_ARG: &str = "--label=Password for 'antigravity' on 'gemini'";

/// Returns the current effective UID from `/proc/self/status` without extra crates.
pub(crate) fn current_uid() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest.split_whitespace().next()?.parse::<u32>().ok();
        }
    }
    None
}

/// Computes missing `XDG_RUNTIME_DIR` and `DBUS_SESSION_BUS_ADDRESS` values for `secret-tool`.
pub(crate) fn resolve_dbus_env_for(
    xdg_runtime_dir: Option<&str>,
    dbus_addr: Option<&str>,
    uid: u32,
    bus_exists: bool,
) -> (Option<String>, Option<String>) {
    let runtime_dir = xdg_runtime_dir
        .map(str::to_string)
        .unwrap_or_else(|| format!("/run/user/{uid}"));
    let set_xdg = (xdg_runtime_dir.is_none() && Path::new(&runtime_dir).exists())
        .then(|| runtime_dir.clone());
    let set_dbus =
        (dbus_addr.is_none() && bus_exists).then(|| format!("unix:path={runtime_dir}/bus"));
    (set_xdg, set_dbus)
}

/// Populates D-Bus session environment variables on child commands when unset (e.g. over SSH).
pub(crate) fn apply_resolved_dbus_env(cmd: &mut Command) {
    let Some(uid) = current_uid() else {
        return;
    };
    let xdg_env = std::env::var("XDG_RUNTIME_DIR").ok();
    let dbus_env = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok();
    let runtime = xdg_env
        .clone()
        .unwrap_or_else(|| format!("/run/user/{uid}"));
    let bus_exists = Path::new(&runtime).join("bus").exists();
    let (set_xdg, set_dbus) =
        resolve_dbus_env_for(xdg_env.as_deref(), dbus_env.as_deref(), uid, bus_exists);
    if let Some(dir) = set_xdg {
        cmd.env("XDG_RUNTIME_DIR", dir);
    }
    if let Some(addr) = set_dbus {
        cmd.env("DBUS_SESSION_BUS_ADDRESS", addr);
    }
}

/// Retrieves the active Antigravity OAuth token from Secret Service.
pub fn get_current_keyring_token() -> Option<String> {
    let mut cmd = Command::new(KEYRING_TOOL_BIN);
    cmd.args([
        KEYRING_CMD_LOOKUP,
        KEYRING_SERVICE_KEY,
        KEYRING_SERVICE_VAL,
        KEYRING_USER_KEY,
        KEYRING_USER_VAL,
    ]);
    apply_resolved_dbus_env(&mut cmd);
    let output = cmd.output().ok()?;

    if !output.status.success() {
        return None;
    }

    normalize_keyring_secret(&output.stdout)
}

/// Compacts valid JSON payloads onto a single line so plaintext GNOME keyrings stay parseable.
pub(crate) fn compact_keyring_payload(token_json: &str) -> Zeroizing<String> {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(token_json) {
        if let Ok(compact) = serde_json::to_string(&value) {
            return Zeroizing::new(compact);
        }
    }
    Zeroizing::new(token_json.to_string())
}

fn run_secret_tool_store(payload: &[u8]) -> std::result::Result<(), String> {
    let mut cmd = Command::new(KEYRING_TOOL_BIN);
    cmd.args([
        KEYRING_CMD_STORE,
        KEYRING_LABEL_ARG,
        KEYRING_SERVICE_KEY,
        KEYRING_SERVICE_VAL,
        KEYRING_USER_KEY,
        KEYRING_USER_VAL,
    ])
    .stdin(Stdio::piped())
    .stderr(Stdio::piped());
    apply_resolved_dbus_env(&mut cmd);
    let mut process = cmd.spawn().map_err(|e| format!("secret-tool: {e}"))?;
    if let Some(mut stdin) = process.stdin.take() {
        let _ = stdin.write_all(payload);
    }
    let output = process
        .wait_with_output()
        .map_err(|e| format!("secret-tool: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
}

/// Stores the active Antigravity OAuth token in Secret Service, auto-repairing a missing
/// or broken plaintext `login` collection once when safe.
pub fn write_keyring_token(token_json: &str) -> bool {
    let payload = compact_keyring_payload(token_json);
    match run_secret_tool_store(payload.as_bytes()) {
        Ok(()) => true,
        Err(stderr) => {
            if doctor::is_missing_login_collection_error(&stderr)
                && doctor::auto_repair_login_collection()
                && run_secret_tool_store(payload.as_bytes()).is_ok()
            {
                return true;
            }
            if !stderr.is_empty() {
                eprintln!("{stderr}");
            }
            false
        }
    }
}

/// Clears the active Antigravity OAuth token from Secret Service.
pub fn clear_keyring_token() -> Result<()> {
    let mut cmd = Command::new(KEYRING_TOOL_BIN);
    cmd.args([
        KEYRING_CMD_CLEAR,
        KEYRING_SERVICE_KEY,
        KEYRING_SERVICE_VAL,
        KEYRING_USER_KEY,
        KEYRING_USER_VAL,
    ]);
    apply_resolved_dbus_env(&mut cmd);
    let status = cmd.status()?;

    if !status.success() {
        bail!(
            "Failed to clear keyring token: secret-tool exited with status {}",
            status
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::keyring::KEYRING_LABEL;

    #[test]
    fn test_keyring_constants() {
        assert_eq!(KEYRING_TOOL_BIN, "secret-tool");
        assert_eq!(KEYRING_SERVICE_KEY, "service");
        assert_eq!(KEYRING_SERVICE_VAL, "gemini");
        assert_eq!(KEYRING_USER_KEY, "username");
        assert_eq!(KEYRING_USER_VAL, "antigravity");
        assert_eq!(KEYRING_LABEL, "Password for 'antigravity' on 'gemini'");
        assert_eq!(
            KEYRING_LABEL_ARG,
            "--label=Password for 'antigravity' on 'gemini'"
        );
    }

    #[test]
    fn test_keyring_lookup_args_construction() {
        let args = [
            KEYRING_CMD_LOOKUP,
            KEYRING_SERVICE_KEY,
            KEYRING_SERVICE_VAL,
            KEYRING_USER_KEY,
            KEYRING_USER_VAL,
        ];
        assert_eq!(
            args,
            ["lookup", "service", "gemini", "username", "antigravity"]
        );
    }

    #[test]
    fn test_keyring_store_args_construction() {
        let args = [
            KEYRING_CMD_STORE,
            KEYRING_LABEL_ARG,
            KEYRING_SERVICE_KEY,
            KEYRING_SERVICE_VAL,
            KEYRING_USER_KEY,
            KEYRING_USER_VAL,
        ];
        assert_eq!(args.len(), 6);
        assert_eq!(args[0], "store");
        assert_eq!(args[1], "--label=Password for 'antigravity' on 'gemini'");
    }

    #[test]
    fn test_keyring_clear_args_construction() {
        let args = [
            KEYRING_CMD_CLEAR,
            KEYRING_SERVICE_KEY,
            KEYRING_SERVICE_VAL,
            KEYRING_USER_KEY,
            KEYRING_USER_VAL,
        ];
        assert_eq!(
            args,
            ["clear", "service", "gemini", "username", "antigravity"]
        );
    }

    #[test]
    fn test_compact_keyring_payload_minifies_pretty_json() {
        let pretty = "{\n  \"id_token_email\": \"alice@example.com\",\n  \"token\": {\n    \"access_token\": \"tok\"\n  }\n}\n";
        let compacted = compact_keyring_payload(pretty);
        assert!(!compacted.contains('\n'));
        assert!(!compacted.contains('\r'));
        let original: serde_json::Value = serde_json::from_str(pretty).expect("valid pretty json");
        let parsed: serde_json::Value = serde_json::from_str(&compacted).expect("valid compact");
        assert_eq!(parsed, original);
    }

    #[test]
    fn test_compact_keyring_payload_preserves_non_json() {
        let encoded = "go-keyring-base64:eyJhIjoxfQ==";
        assert_eq!(compact_keyring_payload(encoded).as_str(), encoded);
    }

    #[test]
    fn test_resolve_dbus_env_for_headless_ssh() {
        let (xdg, dbus) = resolve_dbus_env_for(None, None, 1000, true);
        assert_eq!(dbus.as_deref(), Some("unix:path=/run/user/1000/bus"));
        assert!(xdg.is_none() || xdg.as_deref() == Some("/run/user/1000"));

        let (xdg_set, dbus_set) = resolve_dbus_env_for(
            Some("/custom/runtime"),
            Some("unix:path=/custom/bus"),
            1000,
            true,
        );
        assert_eq!(xdg_set, None);
        assert_eq!(dbus_set, None);

        let (_, dbus_missing) = resolve_dbus_env_for(None, None, 1000, false);
        assert_eq!(dbus_missing, None);
    }
}
