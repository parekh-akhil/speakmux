//! Helpers shared by the xtask integration tests.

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
