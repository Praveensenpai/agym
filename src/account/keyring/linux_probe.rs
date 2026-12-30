//! Pure inspection helpers for Linux GNOME keyring files and Secret Service output.

use crate::account::store::get_home;
use std::fs;
use std::path::PathBuf;

const BINARY_KEYRING_HEADER: &[u8] = b"GnomeKeyring\n\r\0";
pub(super) const COLLECTION_PREFIX: &str = "/org/freedesktop/secrets/collection/";

/// Classified on-disk format of a GNOME keyring file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyringFileStatus {
    Missing,
    ValidPlaintext,
    CorruptPlaintext,
    EncryptedBinary,
    Unknown,
}

/// Returns true when `secret-tool` failed because a Secret Service collection is missing.
pub fn is_missing_login_collection_error(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    lower.contains(COLLECTION_PREFIX) && lower.contains("does not exist")
}

/// Returns true when `busctl --user tree org.freedesktop.secrets` lists a persistent collection.
pub fn has_persistent_collection(tree_output: &str) -> bool {
    for line in tree_output.lines() {
        let Some(pos) = line.find(COLLECTION_PREFIX) else {
            continue;
        };
        let rest = &line[pos + COLLECTION_PREFIX.len()..];
        let name = rest.split('/').next().unwrap_or("").trim();
        if !name.is_empty() && name != "session" {
            return true;
        }
    }
    false
}

/// Classifies the on-disk format of a GNOME keyring file without printing any secrets.
pub fn inspect_keyring_bytes(bytes: &[u8]) -> KeyringFileStatus {
    if bytes.starts_with(BINARY_KEYRING_HEADER) || bytes.contains(&0) {
        return KeyringFileStatus::EncryptedBinary;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return KeyringFileStatus::Unknown;
    };
    if !text.trim_start().starts_with("[keyring]") {
        return KeyringFileStatus::Unknown;
    }
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let is_section = trimmed.starts_with('[') && trimmed.ends_with(']');
        if !is_section && !trimmed.contains('=') {
            return KeyringFileStatus::CorruptPlaintext;
        }
    }
    KeyringFileStatus::ValidPlaintext
}

pub(super) fn keyrings_dir() -> PathBuf {
    get_home().join(".local/share/keyrings")
}

pub(super) fn configured_keyring_name() -> String {
    let raw = fs::read_to_string(keyrings_dir().join("default")).unwrap_or_default();
    let name = raw.trim();
    let safe = !name.is_empty()
        && !name.contains(['/', '\\', '\0'])
        && !name.contains("..")
        && !name.starts_with('.');
    if safe {
        name.to_string()
    } else {
        "login".to_string()
    }
}

pub(super) fn default_keyring_path(name: &str) -> PathBuf {
    keyrings_dir().join(format!("{name}.keyring"))
}

pub(super) fn inspect_keyring_file(name: &str) -> KeyringFileStatus {
    match fs::read(default_keyring_path(name)) {
        Ok(bytes) => inspect_keyring_bytes(&bytes),
        Err(_) => KeyringFileStatus::Missing,
    }
}
