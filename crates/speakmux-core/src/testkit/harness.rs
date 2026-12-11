//! What the generated conformance tests are built from: a runtime, a provider
//! context and servers started from a folder of recordings.

use std::future::Future;
use std::io;
use std::path::Path;

use url::Url;

use super::case::{SttCase, TtsCase};
use super::recording::{Recording, load};
use super::replay::{ReplayServer, replay, silent};
use crate::speech::{
    Credential, ProviderContext, ProviderError, Speech, SttProvider, Transcript, TtsProvider,
    http_client,
};

/// The credential in [`test_context`]. It is a placeholder, not a secret.
const TEST_CREDENTIAL: &str = "speakmux-test-credential";

/// Runs `future` to completion on a new single-threaded Tokio runtime.
///
/// The generated conformance tests use it, so a provider crate does not need
/// its own async test setup for them.
///
/// # Panics
///
/// Panics when the runtime cannot be built, and when `future` panics.
pub fn run<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("the test runtime starts")
        .block_on(future)
}

/// The context a provider under test is built from: a client from
/// [`http_client`] and a placeholder credential.
///
/// # Panics
///
/// Panics when the HTTP client cannot be built.
pub fn test_context() -> ProviderContext {
    ProviderContext {
        http: http_client().expect("the test HTTP client builds"),
        credential: Credential::new(TEST_CREDENTIAL.to_owned()),
    }
}

/// Starts a server that replays the recording `name` from the folder `dir`.
///
/// # Panics
///
/// Panics when the recording cannot be loaded; the message names the
/// recording, the folder and the cause.
pub async fn replay_from(dir: impl AsRef<Path>, name: &str) -> ReplayServer {
    let dir = dir.as_ref();
    replay(&loaded(load(dir, name), dir, name)).await
}

/// Starts a server that replays the recording `name` from `dir` when the
/// folder has one, and a [`silent`] server when it has none.
///
/// It is for a capability a provider may answer without a request, such as a
/// voice list that is fixed in code. A provider that does send a request gets
/// status 404 from the silent server, so a missing recording still fails the
/// check.
///
/// # Panics
///
/// Panics when the recording exists and cannot be loaded.
pub async fn replay_if_recorded(dir: impl AsRef<Path>, name: &str) -> ReplayServer {
    let dir = dir.as_ref();
    match load(dir, name) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => silent().await,
        found => replay(&loaded(found, dir, name)).await,
    }
}

fn loaded(found: io::Result<Recording>, dir: &Path, name: &str) -> Recording {
    match found {
        Ok(recording) => recording,
        Err(error) => panic!(
            "cannot load the recording `{name}` from {}: {error}",
            dir.display()
        ),
    }
}

/// Replays the recording `name` from `dir` to a provider made by `build`, and
/// returns what the plain transcription of `case` gives. The error checks use
/// it with recordings of error responses.
///
/// # Errors
///
/// Returns the provider's error. For a recording of an error response that is
/// the expected outcome.
///
/// # Panics
///
/// Panics when the recording cannot be loaded.
pub async fn replayed_transcribe<P: SttProvider>(
    dir: impl AsRef<Path>,
    name: &str,
    build: impl FnOnce(Url, ProviderContext) -> P,
    case: &SttCase,
) -> Result<Transcript, ProviderError> {
    let server = replay_from(dir, name).await;
    server.provider(build).transcribe(case.request()).await
}

/// Replays the recording `name` from `dir` to a provider made by `build`, and
/// returns what the plain synthesis of `case` gives. The error checks use it
/// with recordings of error responses.
///
/// # Errors
///
/// Returns the provider's error. For a recording of an error response that is
/// the expected outcome.
///
/// # Panics
///
/// Panics when the recording cannot be loaded.
pub async fn replayed_synthesize<P: TtsProvider>(
    dir: impl AsRef<Path>,
    name: &str,
    build: impl FnOnce(Url, ProviderContext) -> P,
    case: &TtsCase,
) -> Result<Speech, ProviderError> {
    let server = replay_from(dir, name).await;
    server.provider(build).synthesize(case.request()).await
}
