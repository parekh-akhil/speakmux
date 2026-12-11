//! Live tests: the calls of the conformance tests, made against Groq itself.
//!
//! They are ignored by default and need a key in `GROQ_API_KEY`:
//!
//! ```sh
//! cargo test -p speakmux-providers --lib groq::live -- --ignored --test-threads=1
//! ```
//!
//! Each test sends its requests through a local capture server. With
//! `SPEAKMUX_RECORD=1` the answers are saved as the recordings the
//! conformance tests replay. Before an answer is saved, the request id Groq
//! puts in it is replaced with zeros and the recording's note says so. An
//! answer that names an organisation is not saved.
//!
//! Run them one at a time, as above, and seldom: every call counts against
//! the key's rate limits.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::env;
use std::path::Path;

use bytes::Bytes;
use speakmux_core::speech::{Credential, ProviderContext, SttProvider, http_client};
use speakmux_core::testkit::{
    CaptureServer, Recording, SttCase, capture, checks, save, test_context,
};
use url::Url;

use super::tests::{
    MODEL, TURBO_MODEL, hindi_case, hindi_recordings, long_case, names_case, recordings, short_case,
};
use super::{BASE_URL, provider_at};
use crate::openai_compatible::OpenAiCompatible;

/// The environment variable that holds the Groq API key.
const KEY_VARIABLE: &str = "GROQ_API_KEY";

/// The environment variable that turns saving on.
const RECORD_VARIABLE: &str = "SPEAKMUX_RECORD";

/// A key Groq does not know, for the recording of a rejected key.
const WRONG_KEY: &str = "gsk_speakmux_live_test_key_that_does_not_exist";

/// A model Groq does not have, for the recording of a rejected request.
const MISSING_MODEL: &str = "speakmux-no-such-model";

/// How a request id in an answer starts.
const REQUEST_ID_PREFIX: &[u8] = b"req_";

/// How an organisation id in an answer starts.
const ORGANISATION_ID_PREFIX: &[u8] = b"org_";

/// The note of a recording whose request id was replaced.
const EDITED_NOTE: &str = "Edited after capture: the request id in `x_groq.id` was replaced with \
                           zeros, because it belongs to the account that made the call. Nothing \
                           else was changed.";

/// The note of the recording [`documented_quota`] builds.
const QUOTA_NOTE: &str = "Not captured: built from the error shape and the `retry-after` header in \
                          Groq's documentation, because the live tests do not provoke a rate \
                          limit. The message is the documentation's description of status 429.";

/// A Groq provider whose requests pass through a capture server.
struct Live {
    server: CaptureServer,
    credential: Credential,
}

impl Live {
    /// Starts a capture server in front of Groq, for calls made with the key
    /// in `GROQ_API_KEY`.
    ///
    /// # Panics
    ///
    /// Panics when the variable is not set or is empty.
    async fn start() -> Self {
        let key = env::var(KEY_VARIABLE).unwrap_or_default();
        assert!(
            !key.trim().is_empty(),
            "{KEY_VARIABLE} is not set: a live test needs a Groq API key"
        );
        Self::with_key(key).await
    }

    async fn with_key(key: impl Into<String>) -> Self {
        Self {
            server: capture(Url::parse(BASE_URL).unwrap()).await,
            credential: Credential::new(key.into()),
        }
    }

    fn provider(&self) -> OpenAiCompatible {
        let context = ProviderContext {
            http: http_client().unwrap(),
            credential: self.credential.clone(),
        };
        provider_at(self.server.url(), context)
    }

    /// Saves Groq's last answer as the recording `name` in `dir`, when
    /// recording is on.
    fn keep(&self, dir: &Path, name: &str) {
        if env::var_os(RECORD_VARIABLE).is_none() {
            return;
        }
        let answer = self
            .server
            .last_recording(name)
            .expect("the call reached Groq");
        let recording = scrubbed(answer);
        assert!(
            !names_an_organisation(&recording),
            "{name}: the answer names an organisation, so it was not saved"
        );
        save(dir, &recording, &self.credential).unwrap();
    }
}

/// `recording` with every request id in a JSON body replaced by zeros of the
/// same length, and a note that says so. A recording without one, and one
/// whose body is not JSON, comes back unchanged.
fn scrubbed(recording: Recording) -> Recording {
    if !is_json(&recording) {
        return recording;
    }
    let mut body = recording.body.to_vec();
    let mut replaced = false;
    let mut from = 0;
    while let Some(found) = position(&body[from..], REQUEST_ID_PREFIX) {
        from += found + REQUEST_ID_PREFIX.len();
        while body.get(from).is_some_and(u8::is_ascii_alphanumeric) {
            body[from] = b'0';
            from += 1;
            replaced = true;
        }
    }
    if !replaced {
        return recording;
    }
    Recording {
        body: Bytes::from(body),
        note: Some(EDITED_NOTE.to_owned()),
        ..recording
    }
}

/// Whether a JSON body holds an organisation id.
fn names_an_organisation(recording: &Recording) -> bool {
    is_json(recording) && position(&recording.body, ORGANISATION_ID_PREFIX).is_some()
}

fn is_json(recording: &Recording) -> bool {
    recording
        .headers
        .iter()
        .any(|(name, value)| name == "content-type" && value.starts_with("application/json"))
}

fn position(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The answer Groq documents for a rate limit: status 429, the error shape of
/// its errors page and the `retry-after` header of its rate-limits page.
pub(super) fn documented_quota() -> Recording {
    let body = r#"{"error":{"message":"Too many requests were sent in a given timeframe.","type":"invalid_request_error"}}"#;
    Recording {
        name: "error_quota".to_owned(),
        status: 429,
        headers: vec![
            ("content-type".to_owned(), "application/json".to_owned()),
            ("retry-after".to_owned(), "2".to_owned()),
        ],
        body: Bytes::from_static(body.as_bytes()),
        note: Some(QUOTA_NOTE.to_owned()),
    }
}

#[tokio::test]
#[ignore = "calls Groq"]
async fn live_stt_sync() {
    let live = Live::start().await;
    checks::stt_sync(&live.provider(), &short_case(MODEL)).await;
    live.keep(&recordings(), "stt_sync");

    checks::stt_sync(&live.provider(), &short_case(TURBO_MODEL)).await;
}

#[tokio::test]
#[ignore = "calls Groq"]
async fn live_stt_language_hint() {
    let live = Live::start().await;
    checks::stt_language_hint(&live.provider(), &short_case(MODEL), None).await;
    live.keep(&recordings(), "stt_language_hint");

    checks::stt_language_hint(&live.provider(), &hindi_case(), None).await;
    live.keep(&hindi_recordings(), "stt_language_hint");
}

#[tokio::test]
#[ignore = "calls Groq"]
async fn live_stt_prompt() {
    let live = Live::start().await;
    checks::stt_prompt(&live.provider(), &names_case(), None).await;
    live.keep(&recordings(), "stt_prompt");
}

#[tokio::test]
#[ignore = "calls Groq"]
async fn live_stt_verbose() {
    let live = Live::start().await;
    checks::stt_verbose(&live.provider(), &long_case()).await;
    live.keep(&recordings(), "stt_verbose");
}

#[tokio::test]
#[ignore = "calls Groq"]
async fn live_stt_word_timestamps() {
    let live = Live::start().await;
    checks::stt_word_timestamps(&live.provider(), &long_case()).await;
    live.keep(&recordings(), "stt_word_timestamps");
}

#[tokio::test]
#[ignore = "calls Groq"]
async fn live_common_error_mapping() {
    let case = short_case(MODEL);
    let stranger = Live::with_key(WRONG_KEY).await;
    let auth = stranger.provider().transcribe(case.request()).await;
    stranger.keep(&recordings(), "error_auth");

    let live = Live::start().await;
    let missing = SttCase {
        model: MISSING_MODEL.to_owned(),
        ..case
    };
    let bad_request = live.provider().transcribe(missing.request()).await;
    live.keep(&recordings(), "error_bad_request");

    checks::common_error_mapping(&auth, &bad_request);
}

/// Writes the recording `error_quota`. It makes no call: see
/// [`documented_quota`].
#[test]
#[ignore = "writes a recording"]
fn the_documented_quota_answer_is_saved_when_recording() {
    if env::var_os(RECORD_VARIABLE).is_some() {
        save(
            &recordings(),
            &documented_quota(),
            &test_context().credential,
        )
        .unwrap();
    }
}

fn json_answer(body: &str) -> Recording {
    Recording {
        name: "answer".to_owned(),
        status: 200,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Bytes::copy_from_slice(body.as_bytes()),
        note: None,
    }
}

#[test]
fn scrubbing_replaces_a_request_id_with_zeros_and_says_so() {
    let answer = json_answer(r#"{"text":" Hi.","x_groq":{"id":"req_01abcXYZ789"}}"#);

    let scrubbed = scrubbed(answer);

    assert_eq!(
        scrubbed.body.as_ref(),
        br#"{"text":" Hi.","x_groq":{"id":"req_00000000000"}}"#
    );
    assert_eq!(scrubbed.note.as_deref(), Some(EDITED_NOTE));
}

#[test]
fn scrubbing_replaces_every_request_id() {
    let answer = json_answer(r#"["req_a1","req_","req_b2c"]"#);

    let scrubbed = scrubbed(answer);

    assert_eq!(scrubbed.body.as_ref(), br#"["req_00","req_","req_000"]"#);
}

#[test]
fn scrubbing_leaves_an_answer_without_a_request_id_alone() {
    let answer = json_answer(r#"{"error":{"message":"Invalid API Key"}}"#);

    assert_eq!(scrubbed(answer.clone()), answer);
}

#[test]
fn scrubbing_leaves_audio_alone() {
    let audio = Recording {
        headers: vec![("content-type".to_owned(), "audio/wav".to_owned())],
        ..json_answer("RIFFreq_abc")
    };

    assert_eq!(scrubbed(audio.clone()), audio);
}

#[test]
fn an_answer_that_names_an_organisation_is_recognised() {
    let named = json_answer(r#"{"error":{"message":"Limit reached in organization `org_01abc`"}}"#);
    let plain = json_answer(r#"{"text":" The organ played."}"#);

    assert!(names_an_organisation(&named));
    assert!(!names_an_organisation(&plain));
}
