use super::*;

#[test]
fn test_validate_ssh_target_rules() {
    for valid in [
        "neko@mochi",
        "mochi",
        "user@100.65.191.86",
        "u_1@host-a.local",
    ] {
        validate_ssh_target(valid).expect("valid ssh target");
    }
    for invalid in [
        "",
        "-oProxyCommand=evil",
        "neko@mochi;id",
        "neko@mochi id",
        "a@b@c",
        "@mochi",
        "neko@",
        "neko@mochi$(id)",
    ] {
        assert!(
            validate_ssh_target(invalid).is_err(),
            "should reject {invalid}"
        );
    }
}

#[test]
fn test_validate_remote_bin_rules() {
    for valid in ["agym", "/home/neko/.local/bin/agym", "~/.local/bin/agym"] {
        validate_remote_bin(valid).expect("valid remote bin");
    }
    for invalid in ["", "-x", "agym;id", "/tmp/a b", "agym'$(id)"] {
        assert!(
            validate_remote_bin(invalid).is_err(),
            "should reject {invalid}"
        );
    }
}

#[test]
fn test_build_framed_stdin_and_scripts() {
    let framed = build_framed_stdin("secret-pw", Some("{\"a\":1}"));
    assert_eq!(framed.as_slice(), b"secret-pw\n{\"a\":1}");

    let mut args = SyncArgs::simple("neko@mochi".to_string());
    args.overwrite = true;
    let push = build_push_script(&args).expect("push script");
    assert!(push.contains("--password-stdin --overwrite --json"));
    assert!(push.contains("trap 'rm -rf \"$d\"' EXIT"));

    args.active = true;
    let pull = build_pull_script(&args).expect("pull script");
    assert!(pull.contains("export -o \"$d/bundle.agym\" --password-stdin --active"));
}
