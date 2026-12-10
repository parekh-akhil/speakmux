//! End-to-end checks of the `speakmux` command line.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[test]
fn version_flag_prints_name_and_version() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_speakmux"))
        .arg("--version")
        .output()
        .expect("binary runs");
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).expect("utf-8");
    assert_eq!(
        text.trim(),
        format!("speakmux {}", env!("CARGO_PKG_VERSION"))
    );
}
