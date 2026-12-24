//! End-to-end checks of `speakmux serve` that end before the gateway
//! listens: a file that cannot be served is refused, printed as
//! `check-config` prints its problems, with exit code 1.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::process::{Command, Output};

const GATEWAY_KEY: &str = "SPEAKMUX_SERVE_FIXTURE_GATEWAY_KEY";

fn serve_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_speakmux"))
        .arg("serve")
        .args(args)
        .current_dir(dir)
        .env_remove(GATEWAY_KEY)
        .output()
        .expect("binary runs")
}

#[test]
fn a_gateway_key_whose_variable_is_not_set_stops_the_server() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/serve");

    let out = serve_in(&dir, &["--config", "unset_key.toml"]);

    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    assert!(lines[0].starts_with("unset_key.toml:5:"), "{stderr}");
    assert!(lines[0].contains(GATEWAY_KEY), "{stderr}");
}

/// A model the kind does not have is reported at its place, with the same
/// lines as `check-config` prints.
#[test]
fn an_unknown_model_is_reported_as_check_config_reports_it() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/serve");
    let run = |command: &str| {
        Command::new(env!("CARGO_BIN_EXE_speakmux"))
            .args([command, "--config", "unknown_model.toml"])
            .current_dir(&dir)
            .env("SPEAKMUX_SERVE_FIXTURE_KEY", "zq-serve-fixture-value")
            .output()
            .expect("binary runs")
    };

    let (served, checked) = (run("serve"), run("check-config"));

    assert_eq!(served.status.code(), Some(1));
    assert_eq!(checked.status.code(), Some(1));
    let stderr = String::from_utf8(served.stderr).unwrap();
    assert_eq!(stderr, String::from_utf8(checked.stderr).unwrap());
    assert!(
        stderr.starts_with("unknown_model.toml:3:15: provider `groq`: model `no-such-model`"),
        "{stderr}"
    );
}

#[test]
fn a_missing_file_stops_the_server() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/serve");

    let out = serve_in(&dir, &["--config", "config.toml"]);

    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.starts_with("config.toml: no such file"), "{stderr}");
}
