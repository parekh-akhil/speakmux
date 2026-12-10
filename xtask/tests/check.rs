//! Repository manifest checks against miniature repository trees.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use speakmux_core::manifest::{Group, Kind, Status, parse, validate};
use xtask::check::{Finding, check, load_valid};
use xtask::discover::discover;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn messages(findings: &[Finding]) -> Vec<&str> {
    findings.iter().map(|f| f.message.as_str()).collect()
}

fn count_containing(findings: &[Finding], needles: &[&str]) -> usize {
    findings
        .iter()
        .filter(|f| needles.iter().all(|needle| f.message.contains(needle)))
        .count()
}

#[test]
fn ok_tree_has_no_findings() {
    assert_eq!(check(&fixture("ok")), Vec::new());
}

#[test]
fn empty_src_has_no_findings() {
    assert_eq!(check(&fixture("empty_src")), Vec::new());
}

#[test]
fn missing_providers_directory_is_a_finding() {
    let findings = check(&fixture("does_not_exist"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
}

#[test]
fn folder_without_manifest_is_reported() {
    let findings = check(&fixture("missing_manifest"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
    assert!(findings[0].message.contains("ghost"));
    assert!(findings[0].message.contains("provider.toml"));
}

#[test]
fn id_that_differs_from_folder_is_reported() {
    let findings = check(&fixture("id_mismatch"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
    assert!(findings[0].message.contains("other_name"));
    assert!(findings[0].message.contains("folder_name"));
}

#[test]
fn duplicate_id_is_reported() {
    let findings = check(&fixture("duplicate_id"));
    assert_eq!(findings.len(), 2, "{:?}", messages(&findings));
    assert_eq!(count_containing(&findings, &["dup", "duplicate"]), 1);
    assert_eq!(count_containing(&findings, &["dup", "folder"]), 2);
}

#[test]
fn done_capability_without_test_function_is_reported() {
    let findings = check(&fixture("done_without_test"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
    assert!(findings[0].message.contains("lacking"));
    assert!(findings[0].message.contains("stt.sync"));
    assert!(findings[0].message.contains("cap_stt_sync"));
}

#[test]
fn unsupported_capability_without_test_function_is_reported() {
    let findings = check(&fixture("unsupported_without_test"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
    assert!(findings[0].message.contains("noneg"));
    assert!(findings[0].message.contains("stt.prompt"));
    assert!(findings[0].message.contains("unsupported_stt_prompt"));
}

#[test]
fn missing_tests_file_counts_as_no_functions() {
    let findings = check(&fixture("no_tests_file"));
    assert_eq!(findings.len(), 19, "{:?}", messages(&findings));
    assert_eq!(count_containing(&findings, &["notests", "cap_"]), 16);
    assert_eq!(count_containing(&findings, &["notests", "unsupported_"]), 3);
}

#[test]
fn unparsable_manifest_is_one_finding_and_others_are_still_checked() {
    let findings = check(&fixture("bad_toml"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
    assert!(findings[0].message.contains("broken"));
    assert!(findings[0].message.contains("line 1"));
}

#[test]
fn empty_manifest_is_one_finding_and_others_are_still_checked() {
    let findings = check(&fixture("empty_manifest"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
    assert!(findings[0].message.contains("empty"));
    assert!(findings[0].message.contains("manifest is empty"));
    assert!(findings[0].file.ends_with("provider.toml"));
}

#[test]
fn non_utf8_manifest_is_one_finding_and_others_are_still_checked() {
    let findings = check(&fixture("not_utf8"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
    assert!(findings[0].message.contains("binary"));
    assert!(findings[0].message.contains("UTF-8"));
}

#[test]
fn validation_findings_carry_provider_id_rule_and_key() {
    let findings = check(&fixture("invalid_manifest"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
    assert!(findings[0].message.contains("badrule"));
    assert!(findings[0].message.contains("SchemaVersion"));
    assert!(findings[0].message.contains("schema"));
}

#[test]
fn findings_are_sorted_by_file_then_message() {
    let findings = check(&fixture("no_tests_file"));
    let mut sorted = findings.clone();
    sorted.sort_by(|a, b| (&a.file, &a.message).cmp(&(&b.file, &b.message)));
    assert_eq!(findings, sorted);
}

#[test]
fn load_valid_returns_manifests_sorted_by_id() {
    let manifests = load_valid(&fixture("ok")).unwrap();
    let ids: Vec<&str> = manifests.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["alpha", "bravo"]);
}

#[test]
fn load_valid_returns_every_finding_on_failure() {
    let findings = load_valid(&fixture("duplicate_id")).unwrap_err();
    assert_eq!(findings, check(&fixture("duplicate_id")));
}

#[test]
fn unreadable_tests_file_is_one_finding_even_without_done_capabilities() {
    let findings = check(&fixture("tests_not_utf8"));
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
    assert!(findings[0].message.contains("quiet"));
    assert!(findings[0].message.contains("tests.rs"));
    assert!(findings[0].file.ends_with("tests.rs"));
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn template_manifest_is_valid() {
    let path = repo_root()
        .join("crates")
        .join("speakmux-providers")
        .join("template")
        .join("provider.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let manifest = parse(&text).unwrap();
    assert_eq!(manifest.id, "template");
    assert_eq!(validate(&manifest), Vec::new());
    let kinds: Vec<Kind> = manifest.models.iter().map(|model| model.kind).collect();
    assert_eq!(kinds, [Kind::Stt, Kind::Tts]);
    for model in &manifest.models {
        assert_eq!(model.group, Group::Paid, "{}", model.id);
        assert!(model.id.starts_with("replace-with-"), "{}", model.id);
    }
    let sections = [
        ("stt", manifest.stt.as_ref()),
        ("tts", manifest.tts.as_ref()),
        ("common", Some(&manifest.common)),
    ];
    for (name, section) in sections {
        let section = section.unwrap_or_else(|| panic!("template has no {name} section"));
        assert!(
            !section.capabilities.is_empty(),
            "{name} has no capabilities"
        );
        for (key, capability) in &section.capabilities {
            assert_eq!(capability.status, Status::Planned, "{name}.{key}");
            let note = capability.note.as_deref().unwrap_or_default();
            assert!(!note.trim().is_empty(), "{name}.{key} has no note");
        }
    }
}

#[test]
fn template_is_not_a_provider_folder() {
    let src = repo_root()
        .join("crates")
        .join("speakmux-providers")
        .join("src");
    let dirs = discover(&src).unwrap();
    assert!(dirs.iter().all(|dir| dir.dir_name != "template"));
}
