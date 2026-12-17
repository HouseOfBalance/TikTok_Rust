use std::{fs, process::Command};
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_tiktok-patcher"))
}

#[test]
fn incompatible_input_never_overwrites_files_or_leaves_a_key() {
    let dir = std::env::temp_dir().join(format!("tiktok-cli-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("broken.apk");
    let dest = dir.join("out.apk");
    let key = dir.join("private.key");
    fs::write(&input, b"bad zip").unwrap();
    for out in [&input, &dest] {
        let r = cli()
            .arg("patch")
            .arg(&input)
            .arg(out)
            .arg("--key")
            .arg(&key)
            .output()
            .unwrap();
        assert!(!r.status.success());
        assert_eq!(fs::read(&input).unwrap(), b"bad zip");
        assert!(!dest.exists());
        assert!(!key.exists());
    }
    fs::remove_file(input).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn invalid_sim_options_are_rejected_before_opening_the_apk() {
    for values in [
        ["US", "310160", "T-Mobile"],
        ["us", "abcd", "Operator"],
        ["vn", "45201", "A\nfeed=1"],
    ] {
        let r = cli()
            .args(["inspect", "unused.apk", "--sim"])
            .args(values)
            .output()
            .unwrap();
        assert!(!r.status.success());
        let message = String::from_utf8_lossy(&r.stderr);
        assert!(
            ["ISO", "MCC/MNC", "operator name"]
                .iter()
                .any(|s| message.contains(s)),
            "{message}"
        );
    }
}
