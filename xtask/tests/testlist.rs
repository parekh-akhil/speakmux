//! The compiled test list: parsing Cargo's output and answering evidence questions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use xtask::testlist::TestList;

fn list(names: &[&str]) -> TestList {
    TestList::from_names(names.iter().map(|name| (*name).to_owned()))
}

#[test]
fn provider_is_the_first_segment_and_test_the_last() {
    let tests = list(&["groq::tests::cap_stt_sync", "groq::live::live_stt_sync"]);
    assert!(tests.has("groq", "cap_stt_sync"));
    assert!(tests.has("groq", "live_stt_sync"));
}

#[test]
fn a_test_belongs_only_to_its_own_provider() {
    let tests = list(&["groq::tests::cap_stt_sync"]);
    assert!(!tests.has("openai", "cap_stt_sync"));
    assert!(!tests.has("groq", "cap_stt_prompt"));
    assert!(!tests.has("tests", "cap_stt_sync"));
}

#[test]
fn a_name_with_one_module_level_still_names_a_provider() {
    let tests = list(&["groq::cap_stt_sync"]);
    assert!(tests.has("groq", "cap_stt_sync"));
}

#[test]
fn a_name_without_a_module_path_names_no_provider() {
    let tests = list(&["cap_stt_sync"]);
    assert!(!tests.has("cap_stt_sync", "cap_stt_sync"));
    assert!(!tests.has("", "cap_stt_sync"));
}

#[test]
fn deeply_nested_modules_are_matched_on_first_and_last_segment() {
    let tests = list(&["groq::a::b::c::cap_tts_voices"]);
    assert!(tests.has("groq", "cap_tts_voices"));
}

#[test]
fn has_live_needs_a_final_segment_starting_with_live() {
    let tests = list(&[
        "groq::live::live_stt_sync",
        "openai::live_module::cap_stt_sync",
    ]);
    assert!(tests.has_live("groq"));
    assert!(!tests.has_live("openai"));
    assert!(!tests.has_live("deepgram"));
}

#[test]
fn terse_line_with_test_kind_is_found() {
    let tests = TestList::from_terse("groq::tests::cap_stt_sync: test\n");
    assert!(tests.has("groq", "cap_stt_sync"));
}

#[test]
fn terse_line_with_benchmark_kind_is_ignored() {
    let tests = TestList::from_terse("groq::bench::cap_stt_sync: benchmark\n");
    assert!(!tests.has("groq", "cap_stt_sync"));
}

#[test]
fn terse_summary_and_blank_lines_are_ignored() {
    let text = "groq::tests::cap_stt_sync: test\r\n\r\n1 test, 0 benchmarks\r\n";
    let tests = TestList::from_terse(text);
    assert!(tests.has("groq", "cap_stt_sync"));
    assert!(!tests.has("1 test, 0 benchmarks", "1 test, 0 benchmarks"));
}

#[test]
fn from_cargo_without_a_cargo_toml_is_an_error_naming_the_problem() {
    let root = common::scratch_dir("testlist", "no_cargo_toml");

    let error = TestList::from_cargo(&root).unwrap_err();

    assert!(error.to_string().contains("Cargo.toml"), "{error}");
}

#[test]
fn from_cargo_in_a_folder_that_does_not_exist_is_an_error() {
    let root = common::scratch_dir("testlist", "no_folder").join("missing");

    assert!(TestList::from_cargo(&root).is_err());
}

#[test]
fn scratch_dir_helper_leaves_an_empty_directory() {
    let root = common::scratch_dir("testlist", "helper");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
}
