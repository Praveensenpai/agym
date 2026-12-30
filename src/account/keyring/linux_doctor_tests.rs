use super::super::probe::{inspect_keyring_bytes, KeyringFileStatus};
use super::*;

const TEST_BINARY_HEADER: &[u8] = b"GnomeKeyring\n\r\0";

#[test]
fn test_missing_login_collection_error_detection() {
    let stderr =
        "secret-tool: Object does not exist at path \"/org/freedesktop/secrets/collection/login\"";
    assert!(is_missing_login_collection_error(stderr));
    let custom =
        "Object does not exist at path \"/org/freedesktop/secrets/collection/Default_5fkeyring\"";
    assert!(is_missing_login_collection_error(custom));
    assert!(!is_missing_login_collection_error("permission denied"));
}

#[test]
fn test_has_persistent_collection() {
    let only_session = "└─ /org/freedesktop/secrets/collection\n  └─ /org/freedesktop/secrets/collection/session\n";
    assert!(!has_persistent_collection(only_session));

    let with_default = "  ├─ /org/freedesktop/secrets/collection/Default_5fkeyring\n  └─ /org/freedesktop/secrets/collection/session\n";
    assert!(has_persistent_collection(with_default));

    let with_login = "  ├─ /org/freedesktop/secrets/collection/login\n  └─ /org/freedesktop/secrets/collection/session\n";
    assert!(has_persistent_collection(with_login));
}

#[test]
fn test_inspect_keyring_bytes_variants() {
    let valid = b"[keyring]\ndisplay-name=Login\nctime=1\n\n[1]\nsecret={\"a\":1}\n";
    assert_eq!(
        inspect_keyring_bytes(valid),
        KeyringFileStatus::ValidPlaintext
    );

    let corrupt = b"[keyring]\ndisplay-name=Login\n\n[1]\nsecret={\n  \"a\": 1\n}\n";
    assert_eq!(
        inspect_keyring_bytes(corrupt),
        KeyringFileStatus::CorruptPlaintext
    );

    let mut binary = TEST_BINARY_HEADER.to_vec();
    binary.extend_from_slice(&[1, 2, 3]);
    assert_eq!(
        inspect_keyring_bytes(&binary),
        KeyringFileStatus::EncryptedBinary
    );
    assert_eq!(inspect_keyring_bytes(b"random"), KeyringFileStatus::Unknown);
}
