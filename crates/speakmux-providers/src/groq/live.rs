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
//! conformance tests replay; any other value, and no value, saves nothing.
//! Before an answer is saved, the request id Groq puts in its `x_groq.id`
//! field is replaced with zeros and the recording's note says so. An answer
//! that names an organisation is not saved.
//!
//! Run them one at a time, as above, and seldom: every call counts against
//! the key's rate limits.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::borrow::Cow;
use std::env;
use std::ffi::OsStr;
use std::path::Path;

use bytes::Bytes;
use serde::Deserialize;
use speakmux_core::speech::{Credential, ProviderContext, SttProvider, http_client};
use speakmux_core::testkit::{
    CaptureServer, Recording, SttCase, capture, checks, load, save, test_context,
};
use url::Url;

use super::tests::{
    MODEL, TURBO_MODEL, documented_quota, hindi_case, hindi_recordings, long_case, names_case,
    recordings, short_case,
};
use super::{BASE_URL, provider_at};
use crate::openai_compatible::OpenAiCompatible;

/// The environment variable that holds the Groq API key.
const KEY_VARIABLE: &str = "GROQ_API_KEY";

/// The environment variable that turns saving on.
const RECORD_VARIABLE: &str = "SPEAKMUX_RECORD";

/// The one value of [`RECORD_VARIABLE`] that turns saving on.
const RECORD_ON: &str = "1";

/// A key Groq does not know, for the recording of a rejected key.
const WRONG_KEY: &str = "gsk_speakmux_live_test_key_that_does_not_exist";

/// A model Groq does not have, for the recording of a rejected request.
const MISSING_MODEL: &str = "speakmux-no-such-model";

/// How a request id in an answer starts. The prefix is kept when the id is
/// replaced, so a reader can still see what the field held.
const REQUEST_ID_PREFIX: &str = "req_";

/// How an organisation id in an answer starts.
const ORGANISATION_ID_PREFIX: &[u8] = b"org_";

/// The note of a recording whose request id was replaced.
const EDITED_NOTE: &str = "Edited after capture: the request id in `x_groq.id` was replaced with \
                           zeros, because it belongs to the account that made the call. Nothing \
                           else was changed.";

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
        Self::with_key(key_from_environment()).await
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
        if !recording_is_on() {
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

/// The key in `GROQ_API_KEY`.
///
/// # Panics
///
/// Panics when the variable is not set or is empty.
fn key_from_environment() -> String {
    let key = env::var(KEY_VARIABLE).unwrap_or_default();
    assert!(
        !key.trim().is_empty(),
        "{KEY_VARIABLE} is not set: a live test needs a Groq API key"
    );
    key
}

/// Whether this run saves the answers it gets.
fn recording_is_on() -> bool {
    turns_recording_on(env::var_os(RECORD_VARIABLE).as_deref())
}

/// Whether `value`, what `SPEAKMUX_RECORD` holds, turns saving on. Only `1`
/// does: an empty value, `0` and any other text leave it off, so a variable
/// that was set to switch recording off does not overwrite the recordings.
fn turns_recording_on(value: Option<&OsStr>) -> bool {
    value == Some(OsStr::new(RECORD_ON))
}

/// The part of a transcription answer that holds the request id.
#[derive(Deserialize)]
struct WithRequestId<'a> {
    #[serde(borrow)]
    x_groq: Option<Extension<'a>>,
}

/// Groq's `x_groq` object.
#[derive(Deserialize)]
struct Extension<'a> {
    #[serde(borrow)]
    id: Option<RequestId<'a>>,
}

/// A request id: borrowed from the body it was read from, unless it is
/// written there with a JSON escape.
#[derive(Deserialize)]
struct RequestId<'a>(#[serde(borrow)] Cow<'a, str>);

/// `recording` with the request id at `x_groq.id` of a JSON body replaced by
/// zeros of the same length, and a note that says so. Only the letters and
/// digits of that one value change: every other byte of the body is kept, so
/// a transcript that happens to hold text like a request id is left alone.
///
/// A recording comes back unchanged when its body is not JSON, is not a JSON
/// object, has no `x_groq.id`, or has one that is not a string.
///
/// # Panics
///
/// Panics when the id is written with a JSON escape. Its place in the body
/// cannot then be found, and an answer must not be saved with the id in it.
fn scrubbed(recording: Recording) -> Recording {
    if !is_json(&recording) {
        return recording;
    }
    let Ok(answer) = serde_json::from_slice::<WithRequestId<'_>>(&recording.body) else {
        return recording;
    };
    let Some(id) = answer.x_groq.and_then(|extension| extension.id) else {
        return recording;
    };
    let RequestId(Cow::Borrowed(id)) = id else {
        panic!(
            "{}: the request id is written with an escape and cannot be replaced",
            recording.name
        );
    };
    // The id borrows from the body, so the distance between the two starts
    // is where the id sits in the body.
    let start = id.as_ptr().addr() - recording.body.as_ptr().addr();
    let kept = id
        .strip_prefix(REQUEST_ID_PREFIX)
        .map_or(0, |_| REQUEST_ID_PREFIX.len());
    let mut body = recording.body.to_vec();
    for byte in &mut body[start + kept..start + id.len()] {
        if byte.is_ascii_alphanumeric() {
            *byte = b'0';
        }
    }
    Recording {
        body: Bytes::from(body),
        note: Some(EDITED_NOTE.to_owned()),
        ..recording
    }
}

/// Whether a JSON body holds an organisation id.
fn names_an_organisation(recording: &Recording) -> bool {
    is_json(recording)
        && recording
            .body
            .windows(ORGANISATION_ID_PREFIX.len())
            .any(|window| window == ORGANISATION_ID_PREFIX)
}

fn is_json(recording: &Recording) -> bool {
    recording
        .headers
        .iter()
        .any(|(name, value)| name == "content-type" && value.starts_with("application/json"))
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
    // The key is read first: without one this test must make no call and
    // replace no recording.
    let key = key_from_environment();
    let case = short_case(MODEL);
    let stranger = Live::with_key(WRONG_KEY).await;
    let auth = stranger.provider().transcribe(case.request()).await;
    stranger.keep(&recordings(), "error_auth");

    let live = Live::with_key(key).await;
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
    if recording_is_on() {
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
fn only_the_value_1_turns_recording_on() {
    let on = |value: &str| turns_recording_on(Some(OsStr::new(value)));

    assert!(on("1"));
    assert!(!turns_recording_on(None));
    for other in ["", "0", "true", "yes", "on", "11", " 1", "1 "] {
        assert!(!on(other), "`{other}` turned recording on");
    }
}

#[test]
fn scrubbing_replaces_the_request_id_with_zeros_and_says_so() {
    let answer = json_answer(r#"{"text":" Hi.","x_groq":{"id":"req_01abcXYZ789"}}"#);

    let scrubbed = scrubbed(answer);

    assert_eq!(
        scrubbed.body.as_ref(),
        br#"{"text":" Hi.","x_groq":{"id":"req_00000000000"}}"#
    );
    assert_eq!(scrubbed.note.as_deref(), Some(EDITED_NOTE));
}

#[test]
fn scrubbing_changes_only_the_id_and_keeps_every_other_byte() {
    let answer = json_answer(
        "{ \"duration\": 12.629312512,\n  \"x_groq\": { \"region\": \"req_west1\", \"id\": \
         \"req_a1-B2\" },\n  \"text\": \"caf\u{e9} \\u0041\", \"id\": \"req_top\" }",
    );

    let scrubbed = scrubbed(answer);

    assert_eq!(
        String::from_utf8_lossy(&scrubbed.body),
        "{ \"duration\": 12.629312512,\n  \"x_groq\": { \"region\": \"req_west1\", \"id\": \
         \"req_00-00\" },\n  \"text\": \"caf\u{e9} \\u0041\", \"id\": \"req_top\" }"
    );
}

#[test]
fn scrubbing_leaves_a_transcript_that_holds_such_text_alone() {
    let answer = json_answer(r#"{"text":" Send req_abc to req_abc.","x_groq":{"id":"req_abc"}}"#);

    let scrubbed = scrubbed(answer);

    assert_eq!(
        scrubbed.body.as_ref(),
        br#"{"text":" Send req_abc to req_abc.","x_groq":{"id":"req_000"}}"#
    );
}

#[test]
fn scrubbing_leaves_an_answer_without_x_groq_alone() {
    for body in [
        r#"{"error":{"message":"Invalid API Key"}}"#,
        r#"{"text":" The ticket is req_abc."}"#,
        r#"{"text":" Hi.","x_groq":{}}"#,
        r#"{"text":" Hi.","x_groq":{"id":12345}}"#,
        r#"["req_a1","req_b2c"]"#,
        "req_abc is not JSON",
    ] {
        let answer = json_answer(body);

        assert_eq!(scrubbed(answer.clone()), answer, "{body}");
    }
}

#[test]
fn scrubbing_replaces_an_id_that_does_not_start_as_expected() {
    let answer = json_answer(r#"{"x_groq":{"id":"01abc"}}"#);

    assert_eq!(
        scrubbed(answer).body.as_ref(),
        br#"{"x_groq":{"id":"00000"}}"#
    );
}

#[test]
#[should_panic(expected = "written with an escape")]
fn scrubbing_refuses_an_id_it_cannot_find_in_the_body() {
    scrubbed(json_answer(r#"{"x_groq":{"id":"req_\u0061bc"}}"#));
}

#[test]
fn scrubbing_leaves_audio_alone() {
    let audio = Recording {
        headers: vec![("content-type".to_owned(), "audio/wav".to_owned())],
        ..json_answer(r#"{"x_groq":{"id":"req_abc"}}"#)
    };

    assert_eq!(scrubbed(audio.clone()), audio);
}

#[test]
fn scrubbing_a_committed_recording_changes_nothing() {
    let committed = [
        (recordings(), "stt_sync"),
        (recordings(), "stt_language_hint"),
        (hindi_recordings(), "stt_language_hint"),
        (recordings(), "stt_prompt"),
        (recordings(), "stt_verbose"),
        (recordings(), "stt_word_timestamps"),
        (recordings(), "error_auth"),
        (recordings(), "error_bad_request"),
        (recordings(), "error_quota"),
    ];

    for (dir, name) in committed {
        let recording = load(&dir, name).unwrap();

        assert_eq!(scrubbed(recording.clone()), recording, "{name}");
    }
}

#[test]
fn an_answer_that_names_an_organisation_is_recognised() {
    let named = json_answer(r#"{"error":{"message":"Limit reached in organization `org_01abc`"}}"#);
    let plain = json_answer(r#"{"text":" The organ played."}"#);

    assert!(names_an_organisation(&named));
    assert!(!names_an_organisation(&plain));
}
