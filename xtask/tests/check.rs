//! Repository manifest checks against miniature repository trees.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use speakmux_core::manifest::{Group, Kind, Status, parse, validate};
use xtask::check::{Finding, check, load_valid};
use xtask::discover::discover;
use xtask::testlist::TestList;

use common::{ok_test_names, scratch_repo};

fn fixture(name: &str) -> PathBuf {
    common::fixture(name)
}

fn no_tests() -> TestList {
    TestList::from_names(Vec::new())
}

fn ok_tests() -> TestList {
    TestList::from_names(ok_test_names())
}

fn tests_without(missing: &[&str]) -> TestList {
    TestList::from_names(
        ok_test_names()
            .into_iter()
            .filter(|name| !missing.contains(&name.as_str())),
    )
}

fn tests_with(extra: &[&str]) -> TestList {
    TestList::from_names(
        ok_test_names()
            .into_iter()
            .chain(extra.iter().map(|name| (*name).to_owned())),
    )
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

fn edit_manifest(root: &Path, provider: &str, from: &str, to: &str) {
    let path = root
        .join("crates")
        .join("speakmux-providers")
        .join("src")
        .join(provider)
        .join("provider.toml");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{from:?} not in the manifest");
    fs::write(&path, text.replacen(from, to, 1)).unwrap();
}

fn provider_dir(root: &Path, provider: &str) -> PathBuf {
    root.join("crates")
        .join("speakmux-providers")
        .join("src")
        .join(provider)
}

fn only_finding(findings: &[Finding]) -> &Finding {
    assert_eq!(findings.len(), 1, "{:?}", messages(findings));
    &findings[0]
}

#[test]
fn ok_tree_has_no_findings() {
    assert_eq!(check(&fixture("ok"), &ok_tests()), Vec::new());
}

#[test]
fn empty_src_has_no_findings() {
    assert_eq!(check(&fixture("empty_src"), &no_tests()), Vec::new());
}

#[test]
fn missing_providers_directory_is_a_finding() {
    let findings = check(&fixture("does_not_exist"), &no_tests());
    assert_eq!(findings.len(), 1, "{:?}", messages(&findings));
}

#[test]
fn folder_without_manifest_is_reported() {
    let findings = check(&fixture("missing_manifest"), &no_tests());
    let finding = only_finding(&findings);
    assert!(finding.message.contains("ghost"));
    assert!(finding.message.contains("provider.toml"));
}

#[test]
fn id_that_differs_from_folder_is_reported() {
    let findings = check(&fixture("id_mismatch"), &no_tests());
    let finding = only_finding(&findings);
    assert!(finding.message.contains("other_name"));
    assert!(finding.message.contains("folder_name"));
}

#[test]
fn duplicate_id_is_reported() {
    let findings = check(&fixture("duplicate_id"), &no_tests());
    assert_eq!(findings.len(), 2, "{:?}", messages(&findings));
    assert_eq!(count_containing(&findings, &["dup", "duplicate"]), 1);
    assert_eq!(count_containing(&findings, &["dup", "folder"]), 2);
}

#[test]
fn unparsable_manifest_is_one_finding_and_others_are_still_checked() {
    let findings = check(&fixture("bad_toml"), &no_tests());
    let finding = only_finding(&findings);
    assert!(finding.message.contains("broken"));
    assert!(finding.message.contains("line 1"));
}

#[test]
fn empty_manifest_is_one_finding_and_others_are_still_checked() {
    let findings = check(&fixture("empty_manifest"), &no_tests());
    let finding = only_finding(&findings);
    assert!(finding.message.contains("empty"));
    assert!(finding.message.contains("manifest is empty"));
    assert!(finding.file.ends_with("provider.toml"));
}

#[test]
fn non_utf8_manifest_is_one_finding_and_others_are_still_checked() {
    let findings = check(&fixture("not_utf8"), &no_tests());
    let finding = only_finding(&findings);
    assert!(finding.message.contains("binary"));
    assert!(finding.message.contains("UTF-8"));
}

#[test]
fn validation_findings_carry_provider_id_rule_and_key() {
    let findings = check(&fixture("invalid_manifest"), &no_tests());
    let finding = only_finding(&findings);
    assert!(finding.message.contains("badrule"));
    assert!(finding.message.contains("SchemaVersion"));
    assert!(finding.message.contains("schema"));
}

#[test]
fn findings_are_sorted_by_file_then_message() {
    let findings = check(&fixture("ok"), &no_tests());
    assert!(findings.len() > 2);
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
    assert_eq!(findings, check(&fixture("duplicate_id"), &no_tests()));
}

#[test]
fn load_valid_does_not_ask_for_test_evidence() {
    assert!(load_valid(&fixture("ok")).is_ok());
}

#[test]
fn done_capability_without_its_cap_test_is_reported() {
    let tests = tests_without(&["alpha::tests::cap_stt_sync"]);
    let findings = check(&fixture("ok"), &tests);
    let finding = only_finding(&findings);
    assert!(finding.message.contains("alpha"));
    assert!(finding.message.contains("stt.sync"));
    assert!(finding.message.contains("done"));
    assert!(finding.message.contains("cap_stt_sync"));
}

#[test]
fn a_cap_test_of_another_provider_is_no_evidence() {
    let tests = tests_without(&["alpha::tests::cap_stt_sync"]);
    assert!(tests.has("bravo", "cap_stt_sync"));
    assert_eq!(check(&fixture("ok"), &tests).len(), 1);
}

#[test]
fn partial_capability_needs_its_cap_test_too() {
    let root = scratch_repo("check", "partial_needs_cap", "ok");
    edit_manifest(
        &root,
        "alpha",
        r#"sync = { status = "done", live_verified = "2026-12-20" }"#,
        r#"sync = { status = "partial", note = "recorded only" }"#,
    );

    assert_eq!(check(&root, &ok_tests()), Vec::new());
    let findings = check(&root, &tests_without(&["alpha::tests::cap_stt_sync"]));
    let finding = only_finding(&findings);
    assert!(finding.message.contains("stt.sync"));
    assert!(finding.message.contains("partial"));
    assert!(finding.message.contains("cap_stt_sync"));
}

#[test]
fn unsupported_capability_without_its_unsupported_test_is_reported() {
    let tests = tests_without(&["alpha::tests::unsupported_stt_prompt"]);
    let findings = check(&fixture("ok"), &tests);
    let finding = only_finding(&findings);
    assert!(finding.message.contains("alpha"));
    assert!(finding.message.contains("stt.prompt"));
    assert!(finding.message.contains("unsupported_stt_prompt"));
}

#[test]
fn planned_capability_needs_no_test() {
    let findings = check(&fixture("ok"), &ok_tests());
    assert_eq!(findings, Vec::new());
    assert!(!ok_tests().has("alpha", "cap_stt_language_detect"));
}

#[test]
fn unsupported_capability_with_a_cap_test_is_reported() {
    let tests = tests_with(&["alpha::tests::cap_stt_prompt"]);
    let findings = check(&fixture("ok"), &tests);
    let finding = only_finding(&findings);
    assert!(finding.message.contains("stt.prompt"));
    assert!(finding.message.contains("unsupported"));
    assert!(finding.message.contains("cap_stt_prompt"));
}

#[test]
fn done_capability_with_an_unsupported_test_is_reported() {
    let tests = tests_with(&["alpha::tests::unsupported_stt_sync"]);
    let findings = check(&fixture("ok"), &tests);
    let finding = only_finding(&findings);
    assert!(finding.message.contains("stt.sync"));
    assert!(finding.message.contains("done"));
    assert!(finding.message.contains("unsupported_stt_sync"));
}

#[test]
fn findings_point_at_the_manifest() {
    let tests = tests_without(&["alpha::tests::cap_stt_sync"]);
    let findings = check(&fixture("ok"), &tests);
    assert!(
        only_finding(&findings)
            .file
            .ends_with("alpha/provider.toml")
    );
}

fn partial_recorded_tests(test: &str) -> PathBuf {
    let root = scratch_repo("check", test, "ok");
    edit_manifest(
        &root,
        "alpha",
        r#"recorded_tests = { status = "done", live_verified = "2026-12-20" }"#,
        r#"recorded_tests = { status = "partial", note = "one model only" }"#,
    );
    root
}

#[test]
fn recordings_folder_with_a_file_satisfies_a_partial_capability() {
    let root = partial_recorded_tests("recordings_present");
    assert_eq!(check(&root, &ok_tests()), Vec::new());
}

#[test]
fn empty_recordings_folder_is_reported() {
    let root = partial_recorded_tests("recordings_empty");
    let recordings = provider_dir(&root, "alpha").join("recordings");
    fs::remove_dir_all(&recordings).unwrap();
    fs::create_dir(&recordings).unwrap();

    let findings = check(&root, &ok_tests());

    let finding = only_finding(&findings);
    assert!(finding.message.contains("alpha"));
    assert!(finding.message.contains("common.recorded_tests"));
    assert!(finding.message.contains("recordings"));
}

#[test]
fn missing_recordings_folder_is_reported() {
    let root = partial_recorded_tests("recordings_missing");
    fs::remove_dir_all(provider_dir(&root, "alpha").join("recordings")).unwrap();

    let findings = check(&root, &ok_tests());

    let finding = only_finding(&findings);
    assert!(finding.message.contains("common.recorded_tests"));
    assert!(finding.message.contains("recordings"));
}

#[test]
fn recordings_in_a_subfolder_count() {
    let root = partial_recorded_tests("recordings_nested");
    let recordings = provider_dir(&root, "alpha").join("recordings");
    fs::remove_dir_all(&recordings).unwrap();
    fs::create_dir_all(recordings.join("model")).unwrap();
    fs::write(recordings.join("model").join("sync.json"), "{}\n").unwrap();

    assert_eq!(check(&root, &ok_tests()), Vec::new());
}

#[test]
fn recordings_folder_with_only_dotfiles_is_reported() {
    let root = partial_recorded_tests("recordings_dotfiles");
    let recordings = provider_dir(&root, "alpha").join("recordings");
    fs::remove_dir_all(&recordings).unwrap();
    fs::create_dir_all(recordings.join("model")).unwrap();
    fs::create_dir_all(recordings.join(".cache")).unwrap();
    fs::write(recordings.join(".gitkeep"), "").unwrap();
    fs::write(recordings.join("model").join(".gitkeep"), "").unwrap();
    fs::write(recordings.join(".cache").join("sync.json"), "{}\n").unwrap();

    let findings = check(&root, &ok_tests());

    let finding = only_finding(&findings);
    assert!(finding.message.contains("common.recorded_tests"));
    assert!(finding.message.contains("holds no recorded file"));
}

/// Makes `link` a symbolic link to the folder `target`. Returns `false` when
/// this platform or account may not create one.
fn link_to_folder(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, link);
    made.is_ok()
}

#[test]
fn a_link_under_recordings_is_not_followed() {
    let root = partial_recorded_tests("recordings_link_cycle");
    let recordings = provider_dir(&root, "alpha").join("recordings");
    fs::remove_dir_all(&recordings).unwrap();
    fs::create_dir_all(recordings.join("model")).unwrap();
    let outside = root.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("sync.json"), "{}\n").unwrap();
    let cycle = link_to_folder(&recordings, &recordings.join("model").join("again"));
    let away = link_to_folder(&outside, &recordings.join("elsewhere"));
    if !(cycle && away) {
        eprintln!("skipped: symbolic links cannot be created here");
        return;
    }

    let findings = check(&root, &ok_tests());

    let finding = only_finding(&findings);
    assert!(finding.message.contains("holds no recorded file"));
}

#[test]
fn recordings_that_is_a_file_is_reported() {
    let root = partial_recorded_tests("recordings_is_file");
    let recordings = provider_dir(&root, "alpha").join("recordings");
    fs::remove_dir_all(&recordings).unwrap();
    fs::write(&recordings, "not a folder\n").unwrap();

    let findings = check(&root, &ok_tests());

    assert!(only_finding(&findings).message.contains("recordings"));
}

#[test]
fn missing_recordings_do_not_matter_for_unsupported_or_planned() {
    for (test, status) in [
        ("recordings_unsupported", "unsupported"),
        ("recordings_planned", "planned"),
    ] {
        let root = scratch_repo("check", test, "ok");
        edit_manifest(
            &root,
            "alpha",
            r#"recorded_tests = { status = "done", live_verified = "2026-12-20" }"#,
            &format!(r#"recorded_tests = {{ status = "{status}", note = "none" }}"#),
        );
        fs::remove_dir_all(provider_dir(&root, "alpha").join("recordings")).unwrap();

        assert_eq!(check(&root, &ok_tests()), Vec::new(), "{status}");
    }
}

fn partial_live_test(test: &str) -> PathBuf {
    let root = scratch_repo("check", test, "ok");
    edit_manifest(
        &root,
        "alpha",
        r#"live_test = { status = "done", live_verified = "2026-12-20" }"#,
        r#"live_test = { status = "partial", note = "speech to text only" }"#,
    );
    root
}

#[test]
fn live_test_with_a_live_test_present_passes() {
    let root = partial_live_test("live_present");
    assert_eq!(check(&root, &ok_tests()), Vec::new());
}

#[test]
fn live_test_without_a_live_test_is_reported() {
    let root = partial_live_test("live_absent");
    let tests = tests_without(&[
        "alpha::live::live_stt_sync",
        "alpha::live::live_tts_synthesis",
    ]);

    let findings = check(&root, &tests);

    let finding = only_finding(&findings);
    assert!(finding.message.contains("alpha"));
    assert!(finding.message.contains("common.live_test"));
    assert!(finding.message.contains("live_"));
}

#[test]
fn a_live_test_of_another_provider_is_no_evidence() {
    let root = partial_live_test("live_other_provider");
    let tests = tests_without(&[
        "alpha::live::live_stt_sync",
        "alpha::live::live_tts_synthesis",
    ]);
    assert!(tests.has_live("bravo"));

    assert_eq!(check(&root, &tests).len(), 1);
}

#[test]
fn planned_live_test_needs_no_live_test() {
    let root = scratch_repo("check", "live_planned", "ok");
    edit_manifest(
        &root,
        "alpha",
        r#"live_test = { status = "done", live_verified = "2026-12-20" }"#,
        r#"live_test = { status = "planned", note = "needs a key" }"#,
    );
    let tests = tests_without(&[
        "alpha::live::live_stt_sync",
        "alpha::live::live_tts_synthesis",
    ]);

    assert_eq!(check(&root, &tests), Vec::new());
}

#[test]
fn docs_page_that_is_done_needs_the_page() {
    let root = scratch_repo("check", "page_missing", "ok");
    fs::remove_file(root.join("docs").join("providers").join("alpha.md")).unwrap();

    let findings = check(&root, &ok_tests());

    let finding = only_finding(&findings);
    assert!(finding.message.contains("alpha"));
    assert!(finding.message.contains("common.docs_page"));
    assert!(finding.message.contains("docs/providers/alpha.md"));
}

#[test]
fn docs_page_that_is_a_folder_is_reported() {
    let root = scratch_repo("check", "page_is_folder", "ok");
    let page = root.join("docs").join("providers").join("alpha.md");
    fs::remove_file(&page).unwrap();
    fs::create_dir(&page).unwrap();

    let findings = check(&root, &ok_tests());

    assert!(
        only_finding(&findings)
            .message
            .contains("docs/providers/alpha.md")
    );
}

#[test]
fn docs_page_that_is_planned_needs_no_page() {
    let root = scratch_repo("check", "page_planned", "ok");
    edit_manifest(
        &root,
        "alpha",
        r#"docs_page = { status = "done", live_verified = "2026-12-20" }"#,
        r#"docs_page = { status = "planned", note = "later" }"#,
    );
    fs::remove_file(root.join("docs").join("providers").join("alpha.md")).unwrap();

    assert_eq!(check(&root, &ok_tests()), Vec::new());
}

#[test]
fn side_with_an_unsupported_reason_asks_for_no_evidence() {
    let tests = TestList::from_names(["halfway::tests::cap_stt_sync".to_owned()]);
    assert_eq!(check(&fixture("reason_side"), &tests), Vec::new());
}

#[test]
fn side_with_an_unsupported_reason_does_not_hide_the_other_side() {
    let findings = check(&fixture("reason_side"), &no_tests());
    let finding = only_finding(&findings);
    assert!(finding.message.contains("stt.sync"));
}

#[test]
fn model_overrides_ask_for_no_test_evidence() {
    let root = scratch_repo("check", "model_override", "ok");
    edit_manifest(
        &root,
        "alpha",
        "[[models]]\nid = \"example-voice-1\"",
        "[models.capabilities.word_timestamps]\nstatus = \"unsupported\"\nnote = \"text only\"\n\n[[models]]\nid = \"example-voice-1\"",
    );

    assert_eq!(check(&root, &ok_tests()), Vec::new());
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
