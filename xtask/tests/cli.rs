//! The `xtask` binary, run against fixture trees with `--repo-root`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command as Process, ExitCode, Output};

use common::{fixture, scratch_repo};
use xtask::cli::{Command, run, run_with};
use xtask::testlist::{TestList, TestListError};

fn xtask(repo_root: &Path, args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_xtask"))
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
fn check_manifests_on_a_tree_without_providers_succeeds() {
    let output = xtask(&fixture("empty_src"), &["check-manifests"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "0 manifests ok\n");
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
    let output = Process::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("check-manifests")
        .arg("--repo-root")
        .arg(fixture("empty_src"))
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "0 manifests ok\n");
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

fn run_in_process(
    root: &Path,
    command: Command,
    tests: Result<TestList, TestListError>,
) -> (ExitCode, String, String) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_with(root, command, &mut out, &mut err, |_| tests);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn check_manifests_passes_when_the_test_list_has_the_evidence() {
    let tests = TestList::from_names(common::ok_test_names());

    let (code, out, _) = run_in_process(&fixture("ok"), Command::CheckManifests, Ok(tests));

    assert_eq!(code, ExitCode::SUCCESS, "{out}");
    assert_eq!(out, "2 manifests ok\n");
}

#[test]
fn check_manifests_prints_one_line_per_missing_evidence() {
    let tests = TestList::from_names(Vec::new());

    let (code, out, _) = run_in_process(&fixture("ok"), Command::CheckManifests, Ok(tests));

    assert_eq!(code, ExitCode::FAILURE);
    assert!(out.contains("cap_stt_sync"), "{out}");
    assert!(
        out.lines().all(|line| line.contains("provider.toml: ")),
        "{out}"
    );
}

#[test]
fn check_manifests_does_not_read_the_test_list_when_there_are_no_manifests() {
    let mut out = Vec::new();
    let mut err = Vec::new();

    let code = run_with(
        &fixture("empty_src"),
        Command::CheckManifests,
        &mut out,
        &mut err,
        |_| -> Result<TestList, TestListError> { panic!("the test list was asked for") },
    );

    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(out).unwrap(), "0 manifests ok\n");
}

#[test]
fn check_manifests_does_not_read_the_test_list_when_a_manifest_is_invalid() {
    let mut out = Vec::new();
    let mut err = Vec::new();

    let code = run_with(
        &fixture("invalid_manifest"),
        Command::CheckManifests,
        &mut out,
        &mut err,
        |_| -> Result<TestList, TestListError> { panic!("the test list was asked for") },
    );

    assert_eq!(code, ExitCode::FAILURE);
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains("badrule: SchemaVersion")
    );
}

#[test]
fn gen_providers_does_not_read_the_test_list() {
    let root = scratch_repo("cli", "gen_providers_no_list", "ok");
    let mut out = Vec::new();
    let mut err = Vec::new();

    let code = run_with(
        &root,
        Command::GenProviders { check: false },
        &mut out,
        &mut err,
        |_| -> Result<TestList, TestListError> { panic!("the test list was asked for") },
    );

    assert_eq!(code, ExitCode::SUCCESS);
    assert!(root.join("PROVIDERS.md").exists());
}

#[test]
fn an_unreadable_test_list_is_one_finding_and_not_a_missing_capability_each() {
    let root = common::scratch_dir("cli", "no_cargo_toml");
    let providers = root.join("crates").join("speakmux-providers").join("src");
    fs::create_dir_all(&providers).unwrap();
    fs::create_dir_all(providers.join("alpha")).unwrap();
    fs::copy(
        fixture("ok").join("crates/speakmux-providers/src/alpha/provider.toml"),
        providers.join("alpha").join("provider.toml"),
    )
    .unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();

    let code = run(&root, Command::CheckManifests, &mut out, &mut err);

    let out = String::from_utf8(out).unwrap();
    assert_eq!(code, ExitCode::FAILURE);
    assert!(out.starts_with("Cargo.toml: "), "{out}");
    assert!(out.contains("test list cannot be read"), "{out}");
    assert!(!out.contains("cap_"), "{out}");
    assert_eq!(out.matches("Cargo.toml: ").count(), 1, "{out}");
}

#[test]
fn a_failing_test_list_is_one_finding_with_the_reason() {
    let error = TestListError::Failed {
        program: "cargo".to_owned(),
        status: "exit status: 101".to_owned(),
        stderr: "error: could not compile `speakmux-providers`".to_owned(),
    };

    let (code, out, _) = run_in_process(&fixture("ok"), Command::CheckManifests, Err(error));

    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(
        out.contains("could not compile `speakmux-providers`"),
        "{out}"
    );
}
