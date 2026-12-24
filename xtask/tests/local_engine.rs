//! Fetching the speech library: which file, and what is kept of a download.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;

use tempfile::TempDir;
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};
use xtask::local_engine::{ARCHIVES, Archive, FOLDER, LocalEngineError, archive_for, ensure};

/// An archive that holds the word `library`.
const WANTED: Archive = Archive {
    os: "linux",
    arch: "x86_64",
    name: "library.tar.bz2",
    sha256: "b718f1354f7247312eca086d9a024afe5fa717ddea5adeddd6f12bcf945b2e8c",
};

/// The text of a file of the repository.
fn repository(file: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    fs::read_to_string(root.join(file)).unwrap()
}

/// A server that answers each request for the archive with the next of
/// `answers`, and the last one from then on.
async fn server(answers: &[ResponseTemplate]) -> MockServer {
    let server = MockServer::start().await;
    for (index, answer) in answers.iter().enumerate() {
        let mock = Mock::given(path("/library.tar.bz2")).respond_with(answer.clone());
        if index + 1 < answers.len() {
            mock.up_to_n_times(1).mount(&server).await;
        } else {
            mock.mount(&server).await;
        }
    }
    server
}

/// Runs [`ensure`] away from the runtime of the test, because it starts one of
/// its own.
async fn ensured(folder: &Path, server: &MockServer) -> (Result<(), LocalEngineError>, String) {
    let (folder, address) = (folder.to_owned(), server.uri());
    tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        let result = ensure(&folder, &address, &WANTED, &mut out);
        (result, String::from_utf8(out).unwrap())
    })
    .await
    .unwrap()
}

fn good() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_string("library")
}

#[test]
fn every_archive_is_of_the_version_the_workspace_names() {
    let line = repository("Cargo.toml")
        .lines()
        .find_map(|line| {
            line.strip_prefix("sherpa-onnx = \"=")?
                .strip_suffix('"')
                .map(str::to_owned)
        })
        .expect("the workspace names one exact version of sherpa-onnx");

    for archive in ARCHIVES {
        assert!(
            archive.name.starts_with(&format!("sherpa-onnx-v{line}-")),
            "{}",
            archive.name
        );
        assert_eq!(archive.sha256.len(), 64);
    }
}

#[test]
fn the_build_script_is_sent_to_the_folder_that_is_filled() {
    assert!(repository(".cargo/config.toml").contains(&format!("value = \"{FOLDER}\"")));
}

#[test]
fn an_unknown_system_has_no_library() {
    assert_eq!(archive_for("freebsd", "x86_64"), None);
    assert_eq!(archive_for("windows", "x86_64").unwrap().os, "windows");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_library_is_fetched_once_and_checked_each_time() {
    let folder = TempDir::new().unwrap();
    let server = server(&[good()]).await;

    let (first, said) = ensured(folder.path(), &server).await;
    first.unwrap();
    assert!(said.contains("downloading"), "{said}");
    let (second, said) = ensured(folder.path(), &server).await;
    second.unwrap();

    assert!(!said.contains("downloading"), "{said}");
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
    assert_eq!(
        fs::read_to_string(folder.path().join(WANTED.name)).unwrap(),
        "library"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_was_changed_is_replaced() {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join(WANTED.name), "changed").unwrap();

    ensured(folder.path(), &server(&[good()]).await)
        .await
        .0
        .unwrap();

    assert_eq!(
        fs::read_to_string(folder.path().join(WANTED.name)).unwrap(),
        "library"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn another_file_than_the_one_wanted_is_not_kept() {
    let folder = TempDir::new().unwrap();
    let server = server(&[ResponseTemplate::new(200).set_body_string("another")]).await;

    let (result, _) = ensured(folder.path(), &server).await;

    assert!(
        matches!(result, Err(LocalEngineError::WrongFile { .. })),
        "{result:?}"
    );
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_download_is_tried_again() {
    let folder = TempDir::new().unwrap();
    let busy = ResponseTemplate::new(503);

    ensured(folder.path(), &server(&[busy.clone(), good()]).await)
        .await
        .0
        .unwrap();
    let missing = server(&[busy]).await;
    fs::remove_file(folder.path().join(WANTED.name)).unwrap();
    let (result, _) = ensured(folder.path(), &missing).await;

    assert!(
        matches!(result, Err(LocalEngineError::Download { .. })),
        "{result:?}"
    );
    assert_eq!(missing.received_requests().await.unwrap().len(), 3);
}
