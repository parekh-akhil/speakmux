//! The `xtask` binary, run against fixture trees with `--repo-root`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::{fixture, scratch_repo};

fn xtask(repo_root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("--repo-root")
        .arg(repo_root)
        .args(args)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn check_manifests_on_a_valid_tree_succeeds() {
    let output = xtask(&fixture("ok"), &["check-manifests"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "2 manifests ok\n");
}

#[test]
fn check_manifests_on_an_invalid_tree_prints_path_and_message() {
    let output = xtask(&fixture("invalid_manifest"), &["check-manifests"]);

    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1, "{text}");
    let (path, message) = lines[0].split_once(": ").unwrap();
    let expected = Path::new("crates")
        .join("speakmux-providers")
        .join("src")
        .join("badrule")
        .join("provider.toml");
    assert_eq!(Path::new(path), expected);
    assert!(
        message.starts_with("badrule: SchemaVersion at schema: "),
        "{message}"
    );
}

#[test]
fn repo_root_option_may_follow_the_subcommand() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("check-manifests")
        .arg("--repo-root")
        .arg(fixture("ok"))
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "2 manifests ok\n");
}

#[test]
fn gen_providers_check_on_a_stale_file_fails_with_the_fix() {
    let root = scratch_repo("cli", "gen_providers_check_stale", "ok");
    fs::write(root.join("PROVIDERS.md"), "# stale\n").unwrap();

    let output = xtask(&root, &["gen-providers", "--check"]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "PROVIDERS.md is out of date; run: cargo xtask gen-providers\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("PROVIDERS.md")).unwrap(),
        "# stale\n"
    );
}

#[test]
fn gen_providers_writes_a_file_that_then_passes_the_check() {
    let root = scratch_repo("cli", "gen_providers_write", "ok");

    let written = xtask(&root, &["gen-providers"]);
    assert_eq!(written.status.code(), Some(0), "{}", stderr(&written));
    let checked = xtask(&root, &["gen-providers", "--check"]);

    assert_eq!(checked.status.code(), Some(0), "{}", stderr(&checked));
    assert!(root.join("PROVIDERS.md").exists());
}

#[test]
fn gen_providers_on_an_invalid_tree_prints_findings_and_writes_nothing() {
    let root = scratch_repo("cli", "gen_providers_invalid", "invalid_manifest");

    let output = xtask(&root, &["gen-providers"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains("badrule: SchemaVersion"),
        "{}",
        stdout(&output)
    );
    assert!(!root.join("PROVIDERS.md").exists());
}
