//! Live tests: the calls of the conformance tests, made against Deepgram
//! itself.
//!
//! They are ignored by default and need a key in `DEEPGRAM_API_KEY`:
//!
//! ```sh
//! cargo test -p speakmux-providers --lib deepgram::live -- --ignored --test-threads=1
//! ```
//!
//! Each test sends its requests through a local capture server. With
//! `SPEAKMUX_RECORD=1` the answers are saved as the recordings the
//! conformance tests will replay; any other value, and no value, saves
//! nothing. Before an answer is saved, the ids of the call (the request id,
//! the clip's SHA-256 and each utterance id) are replaced with zeros and the
//! recording's note says so. A speech answer is audio and is saved as it is.
//! An answer that cannot be cleaned with certainty is not saved and fails the
//! test: see [`fit_to_save`].
//!
//! Run them one at a time, as above, and seldom: every call is billed to the
//! key's account, and the prompt test uses keyterm prompting, which Deepgram
//! bills as an add-on. The speech tests alone are `deepgram::live::live_tts`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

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
    documented_quota, gujarati_case, gujarati_recordings, hindi_case, hindi_recordings, long_case,
    names_case, recordings, short_case, speech_case,
};
use super::{BASE_URL, Deepgram, provider_at};
use crate::live_stream::speech_comes_in_pieces;

/// The environment variable that holds the Deepgram API key.
const KEY_VARIABLE: &str = "DEEPGRAM_API_KEY";

/// The environment variable that turns saving on.
const RECORD_VARIABLE: &str = "SPEAKMUX_RECORD";

/// The one value of [`RECORD_VARIABLE`] that turns saving on.
const RECORD_ON: &str = "1";

/// A key Deepgram does not know, for the recording of a rejected key.
const WRONG_KEY: &str = "speakmux0live0test0key0that0does0not0exist";

/// A model Deepgram does not have, for the recording of a rejected request.
const MISSING_MODEL: &str = "speakmux-no-such-model";

/// A Deepgram adapter whose requests pass through a capture server.
struct Live {
    server: CaptureServer,
    credential: Credential,
}

impl Live {
    /// Starts a capture server in front of Deepgram, for calls made with the
    /// key in `DEEPGRAM_API_KEY`.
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
    fn direct(&self) -> Deepgram {
        let context = ProviderContext::new(http_client().unwrap(), self.credential.clone());
        super::provider(context).unwrap()
    }

    fn provider(&self) -> Deepgram {
        let context = ProviderContext::new(http_client().unwrap(), self.credential.clone());
        provider_at(self.server.url(), context)
    }

    /// Saves Deepgram's last answer as the recording `name` in `dir`, when
    /// recording is on.
    fn keep(&self, dir: &Path, name: &str) {
        if !recording_is_on() {
            return;
        }
        let answer = self
            .server
            .last_recording(name)
            .expect("the call reached Deepgram");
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

/// The key in `DEEPGRAM_API_KEY`.
///
/// # Panics
///
/// Panics when the variable is not set or is empty.
fn key_from_environment() -> String {
    let key = env::var(KEY_VARIABLE).unwrap_or_default();
    assert!(
        !key.trim().is_empty(),
        "{KEY_VARIABLE} is not set: a live test needs a Deepgram API key"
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
#[ignore = "calls Deepgram"]
async fn live_stt_sync() {
    let live = Live::start().await;
    checks::stt_sync(&live.provider(), &short_case()).await;
    live.keep(&recordings(), "stt_sync");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_stt_language_hint() {
    let live = Live::start().await;
    let cases = [
        (short_case(), recordings()),
        (hindi_case(), hindi_recordings()),
        (gujarati_case(), gujarati_recordings()),
    ];
    for (case, dir) in cases {
        checks::stt_language_hint(&live.provider(), &case, None).await;
        live.keep(&dir, "stt_language_hint");
    }
}

/// Deepgram detects Hindi and not Gujarati, so detection is called on the
/// English and Hindi clips only.
#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_stt_language_detect() {
    let live = Live::start().await;
    for (case, dir) in [
        (short_case(), recordings()),
        (hindi_case(), hindi_recordings()),
    ] {
        checks::stt_language_detect(&live.provider(), &case).await;
        live.keep(&dir, "stt_language_detect");
    }
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_stt_prompt() {
    let live = Live::start().await;
    checks::stt_prompt(&live.provider(), &names_case(), None).await;
    live.keep(&recordings(), "stt_prompt");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_stt_verbose() {
    let live = Live::start().await;
    checks::stt_verbose(&live.provider(), &long_case()).await;
    live.keep(&recordings(), "stt_verbose");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_stt_word_timestamps() {
    let live = Live::start().await;
    checks::stt_word_timestamps(&live.provider(), &long_case()).await;
    live.keep(&recordings(), "stt_word_timestamps");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_stt_confidence() {
    let live = Live::start().await;
    checks::stt_confidence(&live.provider(), &short_case()).await;
    live.keep(&recordings(), "stt_confidence");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_tts_synthesis() {
    let live = Live::start().await;
    checks::tts_synthesis(&live.provider(), &speech_case()).await;
    live.keep(&recordings(), "tts_synthesis");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_tts_format_wav() {
    let live = Live::start().await;
    checks::tts_format_wav(&live.provider(), &speech_case()).await;
    live.keep(&recordings(), "tts_format_wav");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_tts_format_pcm() {
    let live = Live::start().await;
    checks::tts_format_pcm(&live.provider(), &speech_case()).await;
    live.keep(&recordings(), "tts_format_pcm");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_tts_format_mp3() {
    let live = Live::start().await;
    checks::tts_format_mp3(&live.provider(), &speech_case()).await;
    live.keep(&recordings(), "tts_format_mp3");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_tts_format_opus() {
    let live = Live::start().await;
    checks::tts_format_opus(&live.provider(), &speech_case()).await;
    live.keep(&recordings(), "tts_format_opus");
}

#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_tts_speed() {
    let live = Live::start().await;
    checks::tts_speed(&live.provider(), &speech_case(), None).await;
    live.keep(&recordings(), "tts_speed");
}

/// The test of `stream` through the capture server, for the recording, and
/// a longer text without it, to see the audio come in pieces, in every
/// format that streams.
#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_tts_stream() {
    let live = Live::start().await;
    checks::tts_stream(&live.provider(), &speech_case()).await;
    live.keep(&recordings(), "tts_stream");
    let formats = [
        AudioFormat::Wav,
        speech_case().pcm(),
        AudioFormat::Mp3,
        AudioFormat::Opus,
        AudioFormat::Flac,
    ];
    for format in formats {
        speech_comes_in_pieces(&live.direct(), &speech_case(), format).await;
    }
}

/// The voice list is fixed in code, so there is no answer to record. The
/// calls show that Deepgram knows the first listed voice of each language
/// under the name the adapter gives it.
#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_tts_voices() {
    let live = Live::start().await;
    let provider = live.provider();
    let case = speech_case();
    checks::tts_voices(&provider, &case).await;

    let listed = provider.voices(&case.model).await.unwrap();
    let mut spoken = Vec::new();
    for voice in listed {
        let language = voice.languages.first().cloned().unwrap_or_default();
        if spoken.contains(&language) {
            continue;
        }
        let by_voice = TtsCase {
            voice: voice.id,
            ..case.clone()
        };
        checks::tts_synthesis(&provider, &by_voice).await;
        spoken.push(language);
    }
}

#[tokio::test]
#[ignore = "calls Deepgram"]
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
    let dir = env::temp_dir().join("speakmux-live-refused-deepgram-recording");
    let refused = Recording {
        name: "error_auth".to_owned(),
        body: Bytes::from_static(br#"{"err_msg":"x","request_id":4711}"#),
        ..documented_quota()
    };

    let failure = panic::catch_unwind(|| {
        save_checked(&dir, refused, &test_context().credential);
    })
    .unwrap_err();

    let message = failure.downcast_ref::<String>().unwrap();
    assert_eq!(
        message,
        "error_auth: `request_id` is not a string, so nothing was saved"
    );
    assert!(!dir.exists());
}

/// The test of a key lists the models of the key's projects, with each
/// speech voice under its model. Nothing is saved: the addresses of the
/// list name the key's projects.
#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_key_check_lists_models() {
    let live = Live::start().await;
    let check = live.provider().check_key().await.unwrap();
    let models = check
        .models
        .expect("Deepgram lists the models of the key's projects");
    let usable = crate::registry::usable_models("deepgram", &models);
    let ids: Vec<&str> = usable.iter().map(|model| model.id.as_str()).collect();
    assert_eq!(ids, ["nova-3", "aura-2"], "{models:?}");
    assert!(!usable[1].voices.is_empty(), "aura-2 lists its voices");
}

/// How long the billed-cost tests wait for Deepgram to record a request.
const BILLED_WAIT: std::time::Duration = std::time::Duration::from_secs(600);

/// How often they ask while they wait.
const BILLED_EVERY: std::time::Duration = std::time::Duration::from_secs(20);

/// Asks Deepgram what it billed for `request` until it knows, for at most
/// [`BILLED_WAIT`], and gives the cost in US dollars.
async fn billed_usd(provider: &Deepgram, request: &str) -> f64 {
    use speakmux_core::speech::BilledCost;
    let until = tokio::time::Instant::now() + BILLED_WAIT;
    loop {
        let found = provider
            .billed_cost(request)
            .await
            .expect("the key reads what Deepgram billed (usage:read)");
        match found {
            BilledCost::Usd(usd) => return usd,
            BilledCost::Pending | BilledCost::NotFound => {
                assert!(
                    tokio::time::Instant::now() < until,
                    "Deepgram did not bill the request within {BILLED_WAIT:?}: {found:?}"
                );
                tokio::time::sleep(BILLED_EVERY).await;
            }
        }
    }
}

/// A transcription keeps the id Deepgram gave it, and the same key reads
/// what Deepgram billed for it. Nothing is saved: the addresses name the
/// key's project. It waits up to ten minutes for Deepgram to record the
/// request.
#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_billed_cost_of_a_transcription() {
    let live = Live::start().await;
    let provider = live.provider();
    let transcript = provider.transcribe(short_case().request()).await.unwrap();
    let [request] = transcript.provider_requests.as_slice() else {
        panic!("one request id: {:?}", transcript.provider_requests);
    };
    let usd = billed_usd(&provider, request).await;
    assert!(usd > 0.0 && usd < 0.01, "{usd}");
}

/// Speech keeps the id of the `dg-request-id` header, and the same key
/// reads what Deepgram billed for it.
#[tokio::test]
#[ignore = "calls Deepgram"]
async fn live_billed_cost_of_speech() {
    let live = Live::start().await;
    let provider = live.provider();
    let speech = provider.synthesize(speech_case().request()).await.unwrap();
    let [request] = speech.provider_requests.as_slice() else {
        panic!("one request id: {:?}", speech.provider_requests);
    };
    let usd = billed_usd(&provider, request).await;
    assert!(usd > 0.0 && usd < 0.01, "{usd}");
}
