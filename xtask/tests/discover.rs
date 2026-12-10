//! Provider folder discovery against miniature repository trees.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use xtask::discover::discover;

fn providers_src(fixture: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(fixture)
        .join("crates")
        .join("speakmux-providers")
        .join("src")
}

#[test]
fn folders_are_found_sorted_and_files_are_ignored() {
    let dirs = discover(&providers_src("ok"));
    let names: Vec<&str> = dirs.iter().map(|d| d.dir_name.as_str()).collect();
    assert_eq!(names, ["alpha", "bravo"]);
}

#[test]
fn manifest_text_is_read() {
    let dirs = discover(&providers_src("ok"));
    let text = dirs[0].manifest_text.as_ref().unwrap().as_ref().unwrap();
    assert!(text.contains("id = \"alpha\""));
}

#[test]
fn folder_without_manifest_has_no_text() {
    let dirs = discover(&providers_src("missing_manifest"));
    assert_eq!(dirs.len(), 1);
    assert!(dirs[0].manifest_text.is_none());
}

#[test]
fn non_utf8_manifest_is_an_error_not_a_panic() {
    let dirs = discover(&providers_src("not_utf8"));
    let binary = dirs.iter().find(|d| d.dir_name == "binary").unwrap();
    let error = binary.manifest_text.as_ref().unwrap().as_ref().unwrap_err();
    assert!(error.contains("UTF-8"));
}

#[test]
fn missing_directory_gives_no_folders() {
    assert!(discover(&providers_src("does_not_exist")).is_empty());
}
