//! Live tests: the calls of the conformance tests, made against the Gemini
//! API itself.
//!
//! They are ignored by default and need a key in `GEMINI_API_KEY`:
//!
//! ```sh
//! cargo test -p speakmux-providers --lib gemini::live -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! Each test of a capability sends its requests through a local capture
//! server. With `SPEAKMUX_RECORD=1` the answers are saved as the recordings
//! the conformance tests will replay; any other value, and no value, saves
//! nothing. Before an answer is saved, the ids of the call (the interaction
//! id and the id of each step) are replaced with zeros after their start and
//! the recording's note says so. An answer that cannot be cleaned with
//! certainty is not saved and fails the test: see [`fit_to_save`].
//!
//! The tests of [`forms`] send each field Google's pages name in two ways
//! and print which one Google takes. They save nothing.
//!
//! Run them one at a time, as above, and seldom: every call counts against
//! the key's rate limits, and a key on a paid plan is billed for it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod forms;
mod sessions;

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::panic;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use speakmux_core::speech::{
    AudioFormat, Credential, ProviderContext, SttProvider, TtsProvider, http_client,
};
use speakmux_core::testkit::{
    CaptureServer, Recording, SttCase, TtsCase, capture, checks, load, save, test_context,
};
use url::Url;

use super::scrub::fit_to_save;
use super::tests::{
    LITE_SPEECH_MODEL, SPEECH_MODEL, clips, documented_quota, long_case, names_case, recordings,
    short_case, speech_case, speech_cases,
};
use super::{BASE_URL, Gemini, provider_at};
use crate::live_stream::speech_comes_in_pieces;

/// The environment variable that holds the Gemini API key.
const KEY_VARIABLE: &str = "GEMINI_API_KEY";

/// The environment variable that turns saving on.
const RECORD_VARIABLE: &str = "SPEAKMUX_RECORD";

/// The one value of [`RECORD_VARIABLE`] that turns saving on.
const RECORD_ON: &str = "1";

/// A key Google does not know, for the recording of a rejected key. It has
/// the length of a real key, 39 characters, and does not start as one does
/// (`AIza`), so the scrubber does not take Google's echo of it for a key.
const WRONG_KEY: &str = "speakmux0live0test0key0not0a0real0one00";

/// A model Google does not have, for the recording of a rejected request.
const MISSING_MODEL: &str = "speakmux-no-such-model";

/// The last of the voices the adapter lists, spoken once to show that Google
/// knows the list beyond the voice of its example.
const LAST_VOICE: &str = "Vindemiatrix";

/// A Gemini adapter whose requests pass through a capture server.
struct Live {
    server: CaptureServer,
    credential: Credential,
}

impl Live {
    /// Starts a capture server in front of the Gemini API, for calls made
    /// with the key in `GEMINI_API_KEY`.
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

    /// The adapter without the capture server, which gives an answer only
    /// once it is whole.
    fn direct(&self) -> Gemini {
        let context = ProviderContext::new(http_client().unwrap(), self.credential.clone());
        super::provider(context).unwrap()
    }

    fn provider(&self) -> Gemini {
        let context = ProviderContext::new(http_client().unwrap(), self.credential.clone());
        provider_at(self.server.url(), context)
    }

    /// Saves Google's last answer as the recording `name` in `dir`, when
    /// recording is on.
    fn keep(&self, dir: &Path, name: &str) {
        if !recording_is_on() {
            return;
        }
        let answer = self
            .server
            .last_recording(name)
            .expect("the call reached Google");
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

/// The key in `GEMINI_API_KEY`.
///
/// # Panics
///
/// Panics when the variable is not set or is empty.
fn key_from_environment() -> String {
    let key = env::var(KEY_VARIABLE).unwrap_or_default();
    assert!(
        !key.trim().is_empty(),
        "{KEY_VARIABLE} is not set: a live test needs a Gemini API key"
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

/// The English, Hindi and Gujarati clips, transcribed with no language.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_stt_sync() {
    let live = Live::start().await;
    for (case, dir) in clips() {
        checks::stt_sync(&live.provider(), &case).await;
        live.keep(&dir, "stt_sync");
    }
}

/// The same clips with their language, sent as the bare code the gateway
/// passes on (`en`, `hi`, `gu`). Google's page lists region tags such as
/// `hi-IN`: [`forms::live_forms_language_code`] shows whether a bare code is
/// taken.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_stt_language_hint() {
    let live = Live::start().await;
    for (case, dir) in clips() {
        checks::stt_language_hint(&live.provider(), &case, None).await;
        live.keep(&dir, "stt_language_hint");
    }
}

#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_stt_prompt() {
    let live = Live::start().await;
    checks::stt_prompt(&live.provider(), &names_case(), None).await;
    live.keep(&recordings(), "stt_prompt");
}

#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_stt_word_timestamps() {
    let live = Live::start().await;
    checks::stt_word_timestamps(&live.provider(), &long_case()).await;
    live.keep(&recordings(), "stt_word_timestamps");
}

#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_tts_synthesis() {
    let live = Live::start().await;
    checks::tts_synthesis(&live.provider(), &speech_case()).await;
    live.keep(&recordings(), "tts_synthesis");
}

/// The English, Hindi and Gujarati sentence on both models, as WAV.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_tts_format_wav() {
    let live = Live::start().await;
    for (case, dir) in speech_cases() {
        checks::tts_format_wav(&live.provider(), &case).await;
        live.keep(&dir, "tts_format_wav");
    }
}

/// The same sentences as 16-bit PCM at 24000 Hz.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_tts_format_pcm() {
    let live = Live::start().await;
    for (case, dir) in speech_cases() {
        checks::tts_format_pcm(&live.provider(), &case).await;
        live.keep(&dir, "tts_format_pcm");
    }
}

/// The test of `stream` through the capture server, for the recording, and
/// a longer text without it, to see the audio come in pieces, on both
/// models and in both formats.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_tts_stream() {
    let live = Live::start().await;
    for (case, dir) in speech_cases() {
        checks::tts_stream(&live.provider(), &case).await;
        live.keep(&dir, "tts_stream");
    }
    for model in [SPEECH_MODEL, LITE_SPEECH_MODEL] {
        let case = TtsCase {
            model: model.to_owned(),
            ..speech_case()
        };
        for format in [
            AudioFormat::Wav,
            AudioFormat::Pcm16 {
                sample_rate: 16_000,
            },
        ] {
            speech_comes_in_pieces(&live.direct(), &case, format).await;
        }
    }
}

/// The voice list is fixed in code, so there is no answer to record. The
/// call shows that Google knows the last listed voice under the name the
/// adapter gives it.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_tts_voices() {
    let live = Live::start().await;
    let provider = live.provider();
    let case = speech_case();
    checks::tts_voices(&provider, &case).await;

    let listed = provider.voices(&case.model).await.unwrap();
    assert!(listed.iter().any(|voice| voice.id == LAST_VOICE));
    let by_voice = TtsCase {
        voice: LAST_VOICE.to_owned(),
        ..case
    };
    checks::tts_synthesis(&provider, &by_voice).await;
}

#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_common_error_mapping() {
    // The key is read first: without one this test must make no call and
    // replace no recording.
    let key = key_from_environment();
    let case = short_case();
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

/// Every recording in `dir` and the folders below it, by folder and name.
/// There is none while the folder does not exist.
fn saved_in(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(saved_in(&path));
        } else if path.extension() == Some(OsStr::new("json")) {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            found.push((dir.to_path_buf(), name));
        }
    }
    found
}

#[test]
fn every_saved_recording_is_fit_to_save_as_it_is() {
    for (dir, name) in saved_in(&recordings()) {
        let recording = load(&dir, &name).unwrap();

        assert_eq!(
            fit_to_save(recording.clone()),
            Ok(recording),
            "{}/{name}",
            dir.display()
        );
    }
}

#[test]
fn the_documented_quota_answer_is_fit_to_save() {
    let documented = documented_quota();

    assert_eq!(fit_to_save(documented.clone()), Ok(documented));
}

#[test]
fn an_answer_that_is_refused_fails_the_test_and_is_not_saved() {
    let dir = env::temp_dir().join("speakmux-live-refused-gemini-recording");
    let refused = Recording {
        name: "stt_sync".to_owned(),
        status: 200,
        body: Bytes::from_static(br#"{"id":4711,"status":"completed"}"#),
        ..documented_quota()
    };

    let failure = panic::catch_unwind(|| {
        save_checked(&dir, refused, &test_context().credential);
    })
    .unwrap_err();

    let message = failure.downcast_ref::<String>().unwrap();
    assert_eq!(
        message,
        "stt_sync: `id` is not a string, so nothing was saved"
    );
    assert!(!dir.exists());
}

/// The test of a key lists Gemini's models, among them those this gateway
/// serves. Nothing is saved: the list is the same for every key.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_key_check_lists_models() {
    let live = Live::start().await;
    let check = live.provider().check_key().await.unwrap();
    let models = check.models.expect("Gemini lists its models");
    let usable = crate::registry::usable_models("gemini", &models);
    assert!(!usable.is_empty(), "{models:?}");
}
