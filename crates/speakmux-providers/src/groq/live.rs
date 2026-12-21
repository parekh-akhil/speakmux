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
//! field is replaced with zeros and the recording's note says so. A speech
//! answer is audio and is saved as it is. An answer that cannot be cleaned
//! with certainty, or that names an organisation, is not saved and fails the
//! test: see [`fit_to_save`].
//!
//! Run them one at a time, as above, and seldom: every call counts against
//! the key's rate limits. The speech tests alone are `groq::live::live_tts`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::env;
use std::ffi::OsStr;
use std::panic;
use std::path::Path;

use bytes::Bytes;
use speakmux_core::speech::{
    Credential, ErrorKind, ProviderContext, SttProvider, TtsProvider, http_client,
};
use speakmux_core::testkit::{
    CaptureServer, Recording, SttCase, TtsCase, capture, checks, load, save, test_context,
};
use url::Url;

use super::scrub::fit_to_save;
use super::tests::{
    MODEL, TURBO_MODEL, arabic_speech_case, documented_quota, hindi_case, hindi_recordings,
    long_case, names_case, recordings, short_case, speech_case,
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
        let context = ProviderContext::new(http_client().unwrap(), self.credential.clone());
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
        save_checked(dir, answer, &self.credential);
    }
}

/// Saves `recording` in `dir` once [`fit_to_save`] has cleaned it. Every
/// recording of the live tests is saved here and nowhere else.
///
/// # Panics
///
/// Panics, and saves nothing, when the recording is refused or cannot be
/// written. The message names the recording and the reason, and no part of
/// the answer.
fn save_checked(dir: &Path, recording: Recording, credential: &Credential) {
    let name = recording.name.clone();
    let fit = fit_to_save(recording)
        .unwrap_or_else(|refusal| panic!("{name}: {refusal}, so nothing was saved"));
    save(dir, &fit, credential).unwrap();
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
async fn live_tts_synthesis() {
    let live = Live::start().await;
    checks::tts_synthesis(&live.provider(), &speech_case()).await;
    live.keep(&recordings(), "tts_synthesis");
}

#[tokio::test]
#[ignore = "calls Groq"]
async fn live_tts_format_wav() {
    let live = Live::start().await;
    checks::tts_format_wav(&live.provider(), &speech_case()).await;
    live.keep(&recordings(), "tts_format_wav");
}

/// The voice list is fixed in code, so there is no answer to record. The
/// calls show that Groq knows a listed voice of each model, and that the
/// lists must be kept apart: it rejects a voice of the other model.
#[tokio::test]
#[ignore = "calls Groq"]
async fn live_tts_voices() {
    let live = Live::start().await;
    let provider = live.provider();
    let (english, arabic) = (speech_case(), arabic_speech_case());

    for case in [&english, &arabic] {
        checks::tts_voices(&provider, case).await;
        let listed = provider.voices(&case.model).await.unwrap();
        let first = listed[0].id.clone();
        assert_ne!(first, case.voice, "the case already speaks with `{first}`");
        let spoken_by_first = TtsCase {
            voice: first,
            ..case.clone()
        };
        checks::tts_synthesis(&provider, &spoken_by_first).await;
    }

    let crossed = TtsCase {
        voice: arabic.voice,
        ..english
    };
    let rejected = provider.synthesize(crossed.request()).await.unwrap_err();
    assert_eq!(rejected.kind(), ErrorKind::InvalidRequest, "{rejected}");
    assert_eq!(rejected.status(), Some(400));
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

    let live = Live::with_key(key).await;
    let missing = SttCase {
        model: MISSING_MODEL.to_owned(),
        ..case
    };
    let bad_request = live.provider().transcribe(missing.request()).await;

    // The check comes first: an answer that is mapped wrongly is not kept.
    checks::common_error_mapping(&auth, &bad_request);
    stranger.keep(&recordings(), "error_auth");
    live.keep(&recordings(), "error_bad_request");
}

/// Writes the recording `error_quota`. It makes no call: see
/// [`documented_quota`].
#[test]
#[ignore = "writes a recording"]
fn the_documented_quota_answer_is_saved_when_recording() {
    if recording_is_on() {
        save_checked(
            &recordings(),
            documented_quota(),
            &test_context().credential,
        );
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
fn a_committed_recording_is_fit_to_save_as_it_is() {
    let committed = [
        (recordings(), "stt_sync"),
        (recordings(), "stt_language_hint"),
        (hindi_recordings(), "stt_language_hint"),
        (recordings(), "stt_prompt"),
        (recordings(), "stt_verbose"),
        (recordings(), "stt_word_timestamps"),
        (recordings(), "tts_synthesis"),
        (recordings(), "tts_format_wav"),
        (recordings(), "error_auth"),
        (recordings(), "error_bad_request"),
        (recordings(), "error_quota"),
    ];

    for (dir, name) in committed {
        let recording = load(&dir, name).unwrap();

        assert_eq!(fit_to_save(recording.clone()), Ok(recording), "{name}");
    }
}

#[test]
fn the_documented_quota_answer_is_fit_to_save() {
    let documented = documented_quota();

    assert_eq!(fit_to_save(documented.clone()), Ok(documented));
}

#[test]
fn an_answer_that_is_refused_fails_the_test_and_is_not_saved() {
    let dir = env::temp_dir().join("speakmux-live-refused-recording");
    let refused = Recording {
        name: "error_auth".to_owned(),
        body: Bytes::from_static(br#"{"x_groq":{"id":4711}}"#),
        ..documented_quota()
    };

    let failure = panic::catch_unwind(|| {
        save_checked(&dir, refused, &test_context().credential);
    })
    .unwrap_err();

    let message = failure.downcast_ref::<String>().unwrap();
    assert_eq!(
        message,
        "error_auth: `x_groq.id` is not a string, so nothing was saved"
    );
    assert!(!dir.exists());
}

/// The test of a key lists the models the key may use, among them the
/// speech-to-text models this gateway serves. Nothing is saved.
#[tokio::test]
#[ignore = "calls Groq"]
async fn live_key_check_lists_models() {
    let live = Live::start().await;
    let check = live.provider().check_key().await.unwrap();
    let models = check.models.expect("Groq lists the models of the key");
    let usable = crate::registry::usable_models("groq", &models);
    let ids: Vec<&str> = usable.iter().map(|model| model.id.as_str()).collect();
    assert!(ids.contains(&TURBO_MODEL), "{models:?}");
}
