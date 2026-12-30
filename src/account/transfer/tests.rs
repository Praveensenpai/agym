use super::crypto::{
    decrypt_payload, encrypt_payload_with_config, KdfConfig, CIPHER_ALGORITHM, ENCRYPTED_FORMAT,
    ENCRYPTED_VERSION, KDF_ALGORITHM,
};
use super::*;
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const TEST_KDF: KdfConfig = KdfConfig {
    m_cost_kib: 1024,
    t_cost: 1,
    p_cost: 1,
};

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("agym-transfer-{label}-{nanos}"));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn sample_bundle(accounts: Vec<ExportedAccount>) -> AccountBundle {
    AccountBundle {
        version: BUNDLE_VERSION,
        exported_at: "2026-12-30T11:25:00Z".to_string(),
        accounts,
    }
}

#[test]
fn test_crypto_round_trip_and_no_plaintext_leak() {
    let secret = br#"{"email":"alice@gmail.com","token":{"refresh_token":"super-secret-rt"}}"#;
    let encrypted = encrypt_payload_with_config(secret, "strong-pass!", TEST_KDF).expect("encrypt");
    assert!(!encrypted.contains("alice@gmail.com"));
    assert!(!encrypted.contains("super-secret-rt"));

    let decrypted = decrypt_payload(&encrypted, "strong-pass!").expect("decrypt");
    assert_eq!(decrypted.as_slice(), secret);
}

#[test]
fn test_crypto_rejects_wrong_password_and_empty_password() {
    let encrypted =
        encrypt_payload_with_config(b"payload", "correct-pw", TEST_KDF).expect("encrypt");
    assert!(decrypt_payload(&encrypted, "wrong-pw").is_err());
    assert!(decrypt_payload(&encrypted, "").is_err());
    assert!(encrypt_payload_with_config(b"payload", "", TEST_KDF).is_err());
}

#[test]
fn test_crypto_rejects_tampered_aad_header() {
    let encrypted = encrypt_payload_with_config(b"payload", "pw", TEST_KDF).expect("encrypt");
    let mut val: Value = serde_json::from_str(&encrypted).expect("json");
    val["kdf"]["t_cost"] = json!(2);
    let tampered = serde_json::to_string(&val).expect("serialize");
    assert!(decrypt_payload(&tampered, "pw").is_err());
}

#[test]
fn test_crypto_rejects_tampered_ciphertext_and_plaintext_json() {
    let encrypted = encrypt_payload_with_config(b"payload", "pw", TEST_KDF).expect("encrypt");
    let mut val: Value = serde_json::from_str(&encrypted).expect("json");
    val["ciphertext"] = json!("AAAA");
    let tampered = serde_json::to_string(&val).expect("serialize");
    assert!(decrypt_payload(&tampered, "pw").is_err());

    let raw = r#"{"version":1,"accounts":[{"email":"a@b.com","token":{}}]}"#;
    assert!(decrypt_payload(raw, "pw").is_err());
}

#[test]
fn test_crypto_rejects_excessive_kdf_memory_and_bad_algorithms() {
    let bad_mem = json!({
        "format": ENCRYPTED_FORMAT,
        "version": ENCRYPTED_VERSION,
        "kdf": {
            "algorithm": KDF_ALGORITHM,
            "m_cost_kib": 999_999_999,
            "t_cost": 3,
            "p_cost": 1,
            "salt": "AAAAAAAAAAAAAAAAAAAAAA=="
        },
        "cipher": {
            "algorithm": CIPHER_ALGORITHM,
            "nonce": "AAAAAAAAAAAAAAAA"
        },
        "ciphertext": "AAAAAAAAAAAAAAAA"
    });
    let err = decrypt_payload(&bad_mem.to_string(), "pw")
        .expect_err("must reject excessive memory")
        .to_string();
    assert!(err.contains("memory cost"));
}

#[test]
fn test_validate_account_email_rules() {
    for valid in ["alice@gmail.com", "a.b+1@sub.example.org"] {
        validate_account_email(valid).expect("valid email");
    }
    for invalid in [
        "",
        "../evil@gmail.com",
        "dir/evil@gmail.com",
        "dir\\evil@gmail.com",
        ".hidden@gmail.com",
        "no-at-sign",
        "@domain.com",
        "local@",
        "a@b@c.com",
        "a b@gmail.com",
        "alice@gmail.com ",
    ] {
        assert!(
            validate_account_email(invalid).is_err(),
            "should reject {invalid}"
        );
    }
}

#[test]
fn test_validate_bundle_rejects_duplicates_and_non_objects() {
    let dup = sample_bundle(vec![
        ExportedAccount {
            email: "Alice@gmail.com".to_string(),
            token: json!({"a": 1}),
        },
        ExportedAccount {
            email: "alice@gmail.com".to_string(),
            token: json!({"a": 2}),
        },
    ]);
    assert!(validate_bundle(&dup).is_err());

    let non_obj = sample_bundle(vec![ExportedAccount {
        email: "alice@gmail.com".to_string(),
        token: json!("not-an-object"),
    }]);
    assert!(validate_bundle(&non_obj).is_err());
    assert!(validate_bundle(&sample_bundle(vec![])).is_err());
}

#[test]
fn test_collect_accounts_skips_dotfiles_and_filters() {
    let dir = unique_temp_dir("collect");
    fs::write(
        dir.join("bob@gmail.com.json"),
        r#"{"id_token_email":"bob@gmail.com"}"#,
    )
    .expect("write bob");
    fs::write(
        dir.join("alice@gmail.com.json"),
        r#"{"id_token_email":"alice@gmail.com"}"#,
    )
    .expect("write alice");
    fs::write(dir.join(".quota_cache.json"), r#"{"cached":true}"#).expect("write dotfile");
    fs::write(dir.join("notes.txt"), "ignored").expect("write txt");

    let all = collect_accounts_for_export(
        &dir,
        &ExportFilter {
            account_query: None,
            active_only: false,
            active_email: None,
        },
    )
    .expect("collect all");
    let emails: Vec<&str> = all.iter().map(|a| a.email.as_str()).collect();
    assert_eq!(emails, vec!["alice@gmail.com", "bob@gmail.com"]);

    let active = collect_accounts_for_export(
        &dir,
        &ExportFilter {
            account_query: None,
            active_only: true,
            active_email: Some("BOB@gmail.com"),
        },
    )
    .expect("collect active");
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].email, "bob@gmail.com");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_apply_import_idempotent_overwrite_dry_run_and_mode() {
    let dir = unique_temp_dir("apply");
    let bundle_v1 = sample_bundle(vec![ExportedAccount {
        email: "alice@gmail.com".to_string(),
        token: json!({"id_token_email": "alice@gmail.com", "token": {"refresh_token": "r1"}}),
    }]);

    let (dry_counts, dry_out) =
        apply_import_bundle(&bundle_v1, &dir, false, true).expect("dry run");
    assert_eq!(dry_counts.created, 1);
    assert_eq!(dry_out[0].action, ImportAction::Create);
    assert!(!dir.join("alice@gmail.com.json").exists());

    let (c1, _) = apply_import_bundle(&bundle_v1, &dir, false, false).expect("create");
    assert_eq!(c1.created, 1);
    let mode = fs::metadata(dir.join("alice@gmail.com.json"))
        .expect("meta")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);

    let (c2, _) = apply_import_bundle(&bundle_v1, &dir, false, false).expect("rerun");
    assert_eq!(c2.unchanged, 1);
    assert!(!c2.mutates_store());

    let bundle_v2 = sample_bundle(vec![ExportedAccount {
        email: "alice@gmail.com".to_string(),
        token: json!({"id_token_email": "alice@gmail.com", "token": {"refresh_token": "r2"}}),
    }]);
    let (c3, _) = apply_import_bundle(&bundle_v2, &dir, false, false).expect("skip");
    assert_eq!(c3.skipped, 1);
    assert!(!c3.mutates_store());

    let (c4, _) = apply_import_bundle(&bundle_v2, &dir, true, false).expect("overwrite");
    assert_eq!(c4.updated, 1);
    assert!(c4.mutates_store());
    let saved = fs::read_to_string(dir.join("alice@gmail.com.json")).expect("read");
    assert!(saved.contains("r2"));
    assert!(!saved.contains('\n'));
    assert!(!saved.contains('\r'));
    let parsed: Value = serde_json::from_str(&saved).expect("valid json");
    assert_eq!(parsed["token"]["refresh_token"], "r2");

    let _ = fs::remove_dir_all(&dir);
}
