//! Live tests: the calls of the conformance tests, made against Gnani itself.
//!
//! They are ignored by default and need a key in `GNANI_API_KEY`:
//!
//! ```sh
//! cargo test -p speakmux-providers --lib gnani::live -- --ignored --test-threads=1
//! ```
//!
//! Each test sends its requests through a local capture server. With
//! `SPEAKMUX_RECORD=1` the answers are saved as the recordings the
//! conformance tests will replay; any other value, and no value, saves
//! nothing. Before an answer is saved, its request ids are replaced with
//! zeros and the recording's note says so. A speech answer is audio and is
//! saved as it is. An answer that cannot be cleaned with certainty is not
//! saved and fails the test: see [`fit_to_save`].
//!
//! Gnani allows one request a second and one at a time, so run them one at a
//! time, as above: each call waits a little over a second after the one
//! before. Every call is billed to the key's account, at 20 rupees an hour of
//! audio and 18 rupees per 10,000 characters; the whole run costs a few
//! rupees of the signup credit. The speech tests alone are
//! `gnani::live::live_tts`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sessions;

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::panic;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bytes::Bytes;
use speakmux_core::speech::{
    AudioFormat, AudioInput, Credential, ErrorKind, ProviderContext, SttProvider, TtsProvider,
    http_client,
};
use speakmux_core::testkit::{
    CaptureServer, Recording, SttCase, TtsCase, capture, checks, load, save, test_context,
};
use url::Url;

use super::scrub::fit_to_save;
use super::tests::{
    OLDER_MODEL, OLDER_SPEECH_MODEL, OLDER_SPEECH_VOICE, SPOKEN_IN_GUJARATI, SPOKEN_IN_HINDI,
    documented_quota, gujarati_case, hindi_case, names_case, recordings, short_case, speech_case,
};
use super::voices::CLONED;
use super::{BASE_URL, Gnani, provider_at};
use crate::live_stream::speech_comes_in_pieces;

/// The environment variable that holds the Gnani API key.
const KEY_VARIABLE: &str = "GNANI_API_KEY";

/// The environment variable that turns saving on.
const RECORD_VARIABLE: &str = "SPEAKMUX_RECORD";

/// The one value of [`RECORD_VARIABLE`] that turns saving on.
const RECORD_ON: &str = "1";

/// A key Gnani does not know, for the recording of a rejected key.
const WRONG_KEY: &str = "speakmux0live0test0key0that0does0not0exist";

/// A model Gnani does not have, for the recording of a rejected request.
const MISSING_MODEL: &str = "speakmux-no-such-model";

/// How long each call waits after the one before: a little over Gnani's
/// limit of one request a second.
const PAUSE: Duration = Duration::from_millis(1100);

/// A Gnani adapter whose requests pass through a capture server.
struct Live {
    server: CaptureServer,
    credential: Credential,
}

impl Live {
    /// Starts a capture server in front of Gnani, for calls made with the key
    /// in `GNANI_API_KEY`.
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

    /// The adapter, once the pause after the last call has passed.
    async fn provider(&self) -> Gnani {
        tokio::time::sleep(PAUSE).await;
        let context = ProviderContext::new(http_client().unwrap(), self.credential.clone());
        provider_at(self.server.url(), context)
    }

    /// The adapter without the capture server, which gives an answer only
    /// once it is whole, after the same pause.
    async fn direct(&self) -> Gnani {
        tokio::time::sleep(PAUSE).await;
        let context = ProviderContext::new(http_client().unwrap(), self.credential.clone());
        super::provider(context).unwrap()
    }

    /// Saves Gnani's last answer as the recording `name` in `dir`, when
    /// recording is on.
    fn keep(&self, dir: &Path, name: &str) {
        if !recording_is_on() {
            return;
        }
        let answer = self
            .server
            .last_recording(name)
            .expect("the call reached Gnani");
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

/// The key in `GNANI_API_KEY`.
///
/// # Panics
///
/// Panics when the variable is not set or is empty.
fn key_from_environment() -> String {
    let key = env::var(KEY_VARIABLE).unwrap_or_default();
    assert!(
        !key.trim().is_empty(),
        "{KEY_VARIABLE} is not set: a live test needs a Gnani API key"
    );
    key
}

/// Whether this run saves the answers it gets.
fn recording_is_on() -> bool {
    turns_recording_on(env::var_os(RECORD_VARIABLE).as_deref())
}

/// Whether `value`, what `SPEAKMUX_RECORD` holds, turns saving on. Only `1`
/// does.
fn turns_recording_on(value: Option<&OsStr>) -> bool {
    value == Some(OsStr::new(RECORD_ON))
}

/// The folder of the recordings of the Hindi clip and sentence.
fn hindi_recordings() -> PathBuf {
    recordings().join("hi")
}

/// The folder of the recordings of the Gujarati clip and sentence.
fn gujarati_recordings() -> PathBuf {
    recordings().join("gu")
}

/// The folder of the recordings of `prisma-v2.5` and `timbre-v2.5`.
fn older_recordings() -> PathBuf {
    recordings().join("older")
}

/// `case` sent to `prisma-v2.5`.
fn older(case: SttCase) -> SttCase {
    SttCase {
        model: OLDER_MODEL.to_owned(),
        ..case
    }
}

/// The speech case with `text`, which names no language, so Gnani finds it
/// from the script.
fn spoken(text: &str) -> TtsCase {
    TtsCase {
        input: text.to_owned(),
        ..speech_case()
    }
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_stt_sync() {
    let live = Live::start().await;
    checks::stt_sync(&live.provider().await, &short_case()).await;
    live.keep(&recordings(), "stt_sync");
}

/// `prisma-v2.5` takes exactly one language and finds none, so it is called
/// with the clip's language.
#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_stt_older_model() {
    let live = Live::start().await;
    checks::stt_language_hint(&live.provider().await, &older(short_case()), None).await;
    live.keep(&older_recordings(), "stt_language_hint");
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_stt_language_hint() {
    let live = Live::start().await;
    let cases = [
        (short_case(), recordings()),
        (hindi_case(), hindi_recordings()),
        (gujarati_case(), gujarati_recordings()),
    ];
    for (case, dir) in cases {
        checks::stt_language_hint(&live.provider().await, &case, None).await;
        live.keep(&dir, "stt_language_hint");
    }
}

/// Detection is on `prisma-v3.0` only, and Gnani names it for the three
/// clips.
#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_stt_language_detect() {
    let live = Live::start().await;
    let cases = [
        (short_case(), recordings()),
        (hindi_case(), hindi_recordings()),
        (gujarati_case(), gujarati_recordings()),
    ];
    for (case, dir) in cases {
        checks::stt_language_detect(&live.provider().await, &case).await;
        live.keep(&dir, "stt_language_detect");
    }
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_stt_prompt() {
    let live = Live::start().await;
    checks::stt_prompt(&live.provider().await, &names_case(), None).await;
    live.keep(&recordings(), "stt_prompt");
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_tts_synthesis() {
    let live = Live::start().await;
    checks::tts_synthesis(&live.provider().await, &speech_case()).await;
    live.keep(&recordings(), "tts_synthesis");

    let cases = [
        (spoken(SPOKEN_IN_HINDI), hindi_recordings()),
        (spoken(SPOKEN_IN_GUJARATI), gujarati_recordings()),
    ];
    for (case, dir) in cases {
        checks::tts_synthesis(&live.provider().await, &case).await;
        live.keep(&dir, "tts_synthesis");
    }

    let older_case = TtsCase {
        model: OLDER_SPEECH_MODEL.to_owned(),
        voice: OLDER_SPEECH_VOICE.to_owned(),
        ..speech_case()
    };
    checks::tts_synthesis(&live.provider().await, &older_case).await;
    live.keep(&older_recordings(), "tts_synthesis");
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_tts_format_wav() {
    let live = Live::start().await;
    checks::tts_format_wav(&live.provider().await, &speech_case()).await;
    live.keep(&recordings(), "tts_format_wav");
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_tts_format_pcm() {
    let live = Live::start().await;
    checks::tts_format_pcm(&live.provider().await, &speech_case()).await;
    live.keep(&recordings(), "tts_format_pcm");
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_tts_format_mp3() {
    let live = Live::start().await;
    checks::tts_format_mp3(&live.provider().await, &speech_case()).await;
    live.keep(&recordings(), "tts_format_mp3");
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_tts_format_opus() {
    let live = Live::start().await;
    checks::tts_format_opus(&live.provider().await, &speech_case()).await;
    live.keep(&recordings(), "tts_format_opus");
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_tts_speed() {
    let live = Live::start().await;
    checks::tts_speed(&live.provider().await, &speech_case(), None).await;
    live.keep(&recordings(), "tts_speed");
}

/// The test of `stream` through the capture server, for the recording, and
/// a longer text without it, to see the audio come in pieces, in each
/// format that streams on `timbre-v3.0` and as WAV on `timbre-v2.5`.
#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_tts_stream() {
    let live = Live::start().await;
    checks::tts_stream(&live.provider().await, &speech_case()).await;
    live.keep(&recordings(), "tts_stream");
    for format in [AudioFormat::Wav, speech_case().pcm(), AudioFormat::Mp3] {
        speech_comes_in_pieces(&live.direct().await, &speech_case(), format).await;
    }
    let older = TtsCase {
        model: OLDER_SPEECH_MODEL.to_owned(),
        voice: OLDER_SPEECH_VOICE.to_owned(),
        ..speech_case()
    };
    speech_comes_in_pieces(&live.direct().await, &older, AudioFormat::Wav).await;
}

/// The voice list is fixed in code, so there is no answer to record. The
/// calls show that Gnani speaks with every voice of `timbre-v3.0` under the
/// name the adapter gives it: 34 calls, about 40 seconds with the pauses.
#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_tts_voices() {
    let live = Live::start().await;
    let case = speech_case();
    let provider = live.provider().await;
    checks::tts_voices(&provider, &case).await;

    let listed = provider.voices(&case.model).await.unwrap();
    assert_eq!(listed.len(), 34);
    let mut refused = Vec::new();
    for voice in listed {
        let by_voice = TtsCase {
            voice: voice.id.clone(),
            ..case.clone()
        };
        let request = by_voice.request();
        if let Err(error) = live.provider().await.synthesize(request).await {
            refused.push(format!("{}: {error}", voice.id));
        }
    }
    assert!(refused.is_empty(), "voices Gnani refused: {refused:#?}");
}

#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_common_error_mapping() {
    // The key is read first: without one this test must make no call and
    // replace no recording.
    let key = key_from_environment();
    let case = short_case();
    let stranger = Live::with_key(WRONG_KEY).await;
    let auth = stranger.provider().await.transcribe(case.request()).await;

    let live = Live::with_key(key).await;
    let missing = SttCase {
        model: MISSING_MODEL.to_owned(),
        ..case
    };
    let bad_request = live.provider().await.transcribe(missing.request()).await;

    // The check comes first: an answer that is mapped wrongly is not kept.
    checks::common_error_mapping(&auth, &bad_request);
    stranger.keep(&recordings(), "error_auth");
    live.keep(&recordings(), "error_bad_request");
}

/// A clip over 30 seconds is refused by Gnani as too large. The adapter
/// itself does not measure clips (the gateway does, before it calls one), so
/// the long clip reaches Gnani.
#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_stt_clip_over_30_seconds_is_too_large() {
    let live = Live::start().await;
    let long = SttCase {
        audio: super::tests::long_clip(),
        ..short_case()
    };
    let error = live
        .provider()
        .await
        .transcribe(long.request())
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InputTooLarge, "{error}");
    live.keep(&recordings(), "error_too_large");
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
    let dir = env::temp_dir().join("speakmux-live-refused-gnani-recording");
    let refused = Recording {
        name: "error_auth".to_owned(),
        body: Bytes::from_static(br#"{"success":false,"request_id":4711}"#),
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

/// The test of a key sends an empty form, which Gnani refuses as invalid
/// once the key is known, so a good key passes and a wrong one does not.
/// Nothing is saved.
#[tokio::test]
#[ignore = "calls Gnani"]
async fn live_key_check() {
    let key = key_from_environment();
    let stranger = Live::with_key(WRONG_KEY).await;
    let refused = stranger.provider().await.check_key().await.unwrap_err();
    assert_eq!(refused.kind(), ErrorKind::Auth, "{refused}");

    let live = Live::with_key(key).await;
    let check = live.provider().await.check_key().await.unwrap();
    assert!(check.models.is_none(), "Gnani lists no models");
}

/// A voice made from the WAV or MP3 file that `SPEAKMUX_CLONE_SAMPLE` names, a
/// recording of whoever runs the test, says a sentence in English, Hindi and
/// Gujarati. Nothing is saved, with recording on either: the answer is that
/// person's voice. Without the variable there is nothing to test.
#[tokio::test]
#[ignore = "calls Gnani, and needs a recording of your own voice"]
async fn live_tts_cloned_voice() {
    let Some(path) = env::var_os("SPEAKMUX_CLONE_SAMPLE").map(PathBuf::from) else {
        println!("SPEAKMUX_CLONE_SAMPLE names no recording, so no voice was made");
        return;
    };
    let extension = path.extension().and_then(OsStr::to_str).unwrap_or_default();
    let sample = AudioInput {
        bytes: fs::read(&path).unwrap().into(),
        format: AudioFormat::from_name(extension).expect("the file is a .wav or a .mp3"),
    };
    let live = Live::start().await;
    let voice = live.provider().await.clone_voice(sample).await.unwrap();
    for text in [&speech_case().input, SPOKEN_IN_HINDI, SPOKEN_IN_GUJARATI] {
        let case = TtsCase {
            model: CLONED.to_owned(),
            voice: voice.clone(),
            input: text.to_owned(),
            ..speech_case()
        };
        checks::tts_synthesis(&live.provider().await, &case).await;
        checks::tts_stream(&live.provider().await, &case).await;
    }
}
