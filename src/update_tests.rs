use super::*;
use serde_json::json;

#[test]
fn test_parse_semver_and_is_newer_version() {
    assert_eq!(parse_semver("0.0.13"), Some((0, 0, 13)));
    assert_eq!(parse_semver("v1.2.3"), Some((1, 2, 3)));
    assert_eq!(parse_semver("V0.10.0-rc1"), Some((0, 10, 0)));
    assert_eq!(parse_semver("invalid"), None);
    assert_eq!(parse_semver("1.2"), None);
    assert_eq!(parse_semver("1.2.3.4"), None);

    assert!(is_newer_version("0.0.13", "v0.0.14"));
    assert!(is_newer_version("0.0.9", "0.0.10"));
    assert!(is_newer_version("0.0.13", "0.1.0"));
    assert!(!is_newer_version("0.0.13", "v0.0.13"));
    assert!(!is_newer_version("0.0.13", "0.0.12"));
    assert!(!is_newer_version("0.0.13", "bad"));
}

#[test]
fn test_platform_asset_name_for() {
    assert_eq!(
        platform_asset_name_for("linux", "x86_64").expect("linux asset"),
        "agym-linux-x86_64.tar.gz"
    );
    assert_eq!(
        platform_asset_name_for("macos", "aarch64").expect("mac arm asset"),
        "agym-macos-arm64.tar.gz"
    );
    assert_eq!(
        platform_asset_name_for("macos", "x86_64").expect("mac intel asset"),
        "agym-macos-x86_64.tar.gz"
    );
    assert!(platform_asset_name_for("windows", "x86_64").is_err());
}

#[test]
fn test_should_check_for_update_24h_throttle_and_ignore() {
    let now = 1_700_100_000;

    let fresh_default = UpdateState::default();
    assert!(should_check_for_update(&fresh_default, now));

    let within_24h = UpdateState {
        last_checked_at: now - UPDATE_CHECK_INTERVAL_SECS + 1,
        ignored_forever: false,
    };
    assert!(!should_check_for_update(&within_24h, now));

    let exactly_24h = UpdateState {
        last_checked_at: now - UPDATE_CHECK_INTERVAL_SECS,
        ignored_forever: false,
    };
    assert!(should_check_for_update(&exactly_24h, now));

    let ignored = UpdateState {
        last_checked_at: 0,
        ignored_forever: true,
    };
    assert!(!should_check_for_update(&ignored, now));
}

#[test]
fn test_update_state_round_trip() {
    let tmp = std::env::temp_dir().join(format!("agym_update_state_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let path = tmp.join(STATE_FILE_NAME);

    assert_eq!(load_update_state_from(&path), UpdateState::default());

    let state = UpdateState {
        last_checked_at: 1_700_000_123,
        ignored_forever: true,
    };
    save_update_state_to(&path, &state).expect("save update state");
    assert_eq!(load_update_state_from(&path), state);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_parse_release_json_matches_asset_and_fallback() {
    let payload = json!({
        "tag_name": "v0.0.14",
        "assets": [
            {
                "name": "agym-macos-arm64.tar.gz",
                "browser_download_url": "https://example.com/mac.tar.gz"
            },
            {
                "name": "agym-linux-x86_64.tar.gz",
                "browser_download_url": "https://example.com/linux.tar.gz"
            }
        ]
    });

    let info = parse_release_json(&payload, "agym-linux-x86_64.tar.gz").expect("parse release");
    assert_eq!(info.version, "0.0.14");
    assert_eq!(info.tag_name, "v0.0.14");
    assert_eq!(info.download_url, "https://example.com/linux.tar.gz");

    let fallback = parse_release_json(
        &json!({ "tag_name": "v0.0.15" }),
        "agym-linux-x86_64.tar.gz",
    )
    .expect("parse fallback release");
    assert_eq!(
        fallback.download_url,
        "https://github.com/Praveensenpai/agym/releases/download/v0.0.15/agym-linux-x86_64.tar.gz"
    );
}

#[test]
fn test_replace_executable_atomically_updates_target() {
    let tmp = std::env::temp_dir().join(format!("agym_replace_bin_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("create tmp dir");

    let src = tmp.join("new_agym");
    let dst = tmp.join("agym");
    fs::write(&src, b"new-binary-bytes").expect("write src");
    fs::write(&dst, b"old-binary-bytes").expect("write dst");

    replace_executable(&src, &dst).expect("replace executable");
    assert_eq!(fs::read(&dst).expect("read dst"), b"new-binary-bytes");

    let mode = fs::metadata(&dst).expect("metadata").permissions().mode() & 0o777;
    assert_eq!(mode, 0o755);

    let _ = fs::remove_dir_all(&tmp);
}
