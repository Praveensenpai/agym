use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_agym");

struct TestEnv {
    src_home: PathBuf,
    dst_home: PathBuf,
    fake_bin: PathBuf,
    bundle_path: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let src_home = std::env::temp_dir().join(format!("agym-cli-src-{label}-{nanos}"));
        let dst_home = std::env::temp_dir().join(format!("agym-cli-dst-{label}-{nanos}"));
        let fake_bin = src_home.join("bin");
        let bundle_path = src_home.join("backup.agym");

        fs::create_dir_all(src_home.join(".gemini-accounts")).expect("src accounts dir");
        fs::create_dir_all(dst_home.join(".gemini-accounts")).expect("dst accounts dir");
        fs::create_dir_all(&fake_bin).expect("fake bin dir");

        let stub = fake_bin.join("secret-tool");
        fs::write(&stub, "#!/bin/sh\nexit 1\n").expect("write stub");
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).expect("chmod stub");

        fs::write(
            src_home.join(".gemini-accounts/alice@gmail.com.json"),
            r#"{"id_token_email":"alice@gmail.com","token":{"access_token":"tok-a","refresh_token":"ref-a"}}"#,
        )
        .expect("write alice");
        fs::write(
            src_home.join(".gemini-accounts/.quota_cache.json"),
            r#"{"ignore":true}"#,
        )
        .expect("write cache");

        Self {
            src_home,
            dst_home,
            fake_bin,
            bundle_path,
        }
    }

    fn run(&self, home: &Path, password: Option<&str>, args: &[&str]) -> Output {
        let mut cmd = Command::new(BIN);
        cmd.env("HOME", home)
            .env("PATH", &self.fake_bin)
            .env_remove("AGYM_PASSWORD")
            .stdin(Stdio::null())
            .args(args);
        if let Some(pw) = password {
            cmd.env("AGYM_PASSWORD", pw);
        }
        cmd.output().expect("run agym")
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.src_home);
        let _ = fs::remove_dir_all(&self.dst_home);
    }
}

fn assert_export_checks(env: &TestEnv) {
    let bundle = env.bundle_path.to_str().expect("utf8");
    let dry = env.run(
        &env.src_home,
        None,
        &["export", "-o", bundle, "--dry-run", "--json"],
    );
    assert!(
        dry.status.success(),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let dry_json: Value = serde_json::from_slice(&dry.stdout).expect("dry json");
    assert_eq!(dry_json["count"], 1);
    assert!(!env.bundle_path.exists());

    let exported = env.run(
        &env.src_home,
        Some("test-passphrase-123"),
        &["export", "-o", bundle, "--json"],
    );
    assert!(
        exported.status.success(),
        "{}",
        String::from_utf8_lossy(&exported.stderr)
    );
    let mode = fs::metadata(&env.bundle_path)
        .expect("bundle meta")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
    let raw = fs::read_to_string(&env.bundle_path).expect("read bundle");
    assert!(!raw.contains("alice@gmail.com"));
    assert!(!raw.contains("ref-a"));

    let refuse = env.run(
        &env.src_home,
        Some("test-passphrase-123"),
        &["export", "-o", bundle],
    );
    assert!(!refuse.status.success());
}

fn assert_import_checks(env: &TestEnv) {
    let bundle = env.bundle_path.to_str().expect("utf8");
    let bad_pw = env.run(&env.dst_home, Some("wrong-pass"), &["import", bundle]);
    assert!(!bad_pw.status.success());
    assert!(!env
        .dst_home
        .join(".gemini-accounts/alice@gmail.com.json")
        .exists());

    let imported = env.run(
        &env.dst_home,
        Some("test-passphrase-123"),
        &["import", bundle, "--json"],
    );
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );
    let stdout = String::from_utf8_lossy(&imported.stdout);
    assert!(!stdout.contains("ref-a"));
    let report: Value = serde_json::from_str(&stdout).expect("import json");
    assert_eq!(report["counts"]["created"], 1);

    let dst_file = env.dst_home.join(".gemini-accounts/alice@gmail.com.json");
    assert_eq!(
        fs::metadata(&dst_file).expect("meta").permissions().mode() & 0o777,
        0o600
    );
    let dst_raw = fs::read_to_string(&dst_file).expect("read imported");
    assert!(!dst_raw.contains('\n'));
    assert!(!dst_raw.contains('\r'));
    let dst_json: Value = serde_json::from_str(&dst_raw).expect("valid imported json");
    assert_eq!(dst_json["id_token_email"], "alice@gmail.com");

    let rerun = env.run(
        &env.dst_home,
        Some("test-passphrase-123"),
        &["import", bundle, "--json"],
    );
    assert!(rerun.status.success());
    let rerun_json: Value = serde_json::from_slice(&rerun.stdout).expect("rerun json");
    assert_eq!(rerun_json["counts"]["unchanged"], 1);
}

#[test]
fn test_export_and_import_encrypted_round_trip_and_guards() {
    let env = TestEnv::new("roundtrip");
    assert_export_checks(&env);
    assert_import_checks(&env);
}
