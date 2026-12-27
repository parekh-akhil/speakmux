//! The file with the licences of what a release ships.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;

use xtask::licences::{Package, page};

fn package(root: &Path, name: &str, files: &[(&str, &str)]) -> Package {
    let folder = root.join(name);
    fs::create_dir(&folder).unwrap();
    for (file, text) in files {
        fs::write(folder.join(file), text).unwrap();
    }
    Package {
        name: format!("{name} 1.0.0"),
        licence: "MIT".to_owned(),
        folder,
    }
}

#[test]
fn a_text_is_written_once_for_all_that_share_it() {
    let root = tempfile::tempdir().unwrap();
    let one = package(root.path(), "one", &[("LICENSE", "The words.\n")]);
    let two = package(root.path(), "two", &[("license.md", "The words.\r\n")]);
    let page = page(&[two, one], &[]).unwrap();
    assert_eq!(page.matches("The words.").count(), 1);
    assert!(page.contains("one 1.0.0 (MIT)\ntwo 1.0.0 (MIT)\n"));
}

#[test]
fn a_package_without_a_text_is_named_with_its_licence() {
    let root = tempfile::tempdir().unwrap();
    let bare = package(root.path(), "bare", &[("license.rs", "fn main() {}")]);
    let page = page(&[bare], &[]).unwrap();
    assert!(!page.contains("fn main"));
    let (_, end) = page.split_once("bare 1.0.0 (MIT)").unwrap();
    assert!(end.contains("come without a file for their licence"));
}

#[test]
fn the_parts_of_the_speech_library_are_in_it() {
    let page = page(&[], &[("utf8proc".to_owned(), "Its words.".to_owned())]).unwrap();
    assert!(page.contains("utf8proc\n"));
    assert!(page.contains("Its words."));
}
