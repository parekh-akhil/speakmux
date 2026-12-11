//! Helpers shared by the xtask integration tests.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

/// The `xtask/tests` directory.
pub fn tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

/// The named fixture tree under `xtask/tests/fixtures`.
pub fn fixture(name: &str) -> PathBuf {
    tests_dir().join("fixtures").join(name)
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A fresh copy of the named fixture tree, so tests never write into fixtures.
pub fn scratch_repo(group: &str, test: &str, fixture_name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(group)
        .join(test);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    copy_dir(&fixture(fixture_name), &root);
    root
}

const OK_PROVIDER_TESTS: [&str; 21] = [
    "tests::cap_stt_sync",
    "tests::cap_stt_language_hint",
    "tests::cap_stt_verbose",
    "tests::cap_stt_max_clip",
    "tests::cap_stt_word_timestamps",
    "tests::cap_tts_speed",
    "tests::cap_common_error_mapping",
    "tests::cap_tts_synthesis",
    "tests::cap_tts_voices",
    "tests::cap_tts_format_wav",
    "tests::cap_tts_format_pcm",
    "tests::cap_tts_format_mp3",
    "tests::cap_common_multi_credential",
    "tests::cap_common_outbound_proxy",
    "tests::cap_common_passthrough",
    "tests::cap_common_cost_estimate",
    "tests::unsupported_stt_prompt",
    "tests::unsupported_stt_confidence",
    "tests::unsupported_tts_format_opus",
    "live::live_stt_sync",
    "live::live_tts_synthesis",
];

/// The test names, as Cargo prints them, that make the `ok` fixture's providers
/// `alpha` and `bravo` pass every evidence check.
pub fn ok_test_names() -> Vec<String> {
    ["alpha", "bravo"]
        .iter()
        .flat_map(|provider| {
            OK_PROVIDER_TESTS
                .iter()
                .map(move |test| format!("{provider}::{test}"))
        })
        .collect()
}

/// An empty directory under the test target directory.
pub fn scratch_dir(group: &str, test: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(group)
        .join(test);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    root
}
