//! The conformance kit end to end: `provider_conformance!` on a small provider
//! that speaks HTTP, the checks that look at the request, and the checks for
//! unsupported capabilities.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod testkit_fake;

use std::path::PathBuf;
use std::sync::OnceLock;

use async_trait::async_trait;
use bytes::Bytes;
use serde_json::json;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ProviderContext, ProviderError, Speech, TtsProvider, TtsRequest, Voice,
};
use speakmux_core::testkit::{
    Recording, SttCase, TtsCase, checks, replay_from, replay_if_recorded, run, save, silent,
    test_context, unsupported,
};
use testkit_fake::{Fake, Mode};
use url::Url;

const WAV: &[u8] = b"RIFF\x24\x00\x00\x00WAVEfmt ";

fn stt_case() -> SttCase {
    let audio = AudioInput {
        bytes: Bytes::from_static(WAV),
        format: AudioFormat::Wav,
    };
    SttCase::new("model-a", audio, "en")
}

fn tts_case() -> TtsCase {
    TtsCase::new("model-b", "ava", "Hello there.", AudioFormat::Wav)
}

fn json_recording(name: &str, status: u16, body: serde_json::Value) -> Recording {
    Recording {
        name: name.into(),
        status,
        headers: vec![("content-type".into(), "application/json".into())],
        body: Bytes::from(body.to_string()),
        note: None,
    }
}

fn audio_recording(name: &str, mime: &str) -> Recording {
    Recording {
        name: name.into(),
        status: 200,
        headers: vec![("content-type".into(), mime.into())],
        body: Bytes::from_static(WAV),
        note: None,
    }
}

fn fixtures() -> Vec<Recording> {
    let spans = json!([
        { "start": 0.0, "end": 0.7, "text": "hello", "word": "hello" },
        { "start": 0.7, "end": 1.5, "text": "there", "word": "there" },
    ]);
    let error = |message: &str| json!({ "error": { "message": message } });
    vec![
        json_recording("stt_sync", 200, json!({ "text": "hello there" })),
        json_recording("stt_language_hint", 200, json!({ "text": "hello there" })),
        json_recording(
            "stt_language_detect",
            200,
            json!({ "text": "hello there", "language": "en" }),
        ),
        json_recording("stt_prompt", 200, json!({ "text": "hello there" })),
        json_recording(
            "stt_verbose",
            200,
            json!({ "text": "hello there", "duration": 1.5, "segments": spans }),
        ),
        json_recording(
            "stt_word_timestamps",
            200,
            json!({ "text": "hello there", "words": spans }),
        ),
        json_recording(
            "stt_confidence",
            200,
            json!({ "text": "hello there", "confidence": 0.92 }),
        ),
        audio_recording("tts_synthesis", "audio/wav"),
        audio_recording("tts_format_wav", "audio/wav"),
        audio_recording("tts_format_mp3", "audio/mpeg"),
        audio_recording("tts_format_opus", "audio/opus"),
        audio_recording("tts_format_pcm", "audio/pcm"),
        audio_recording("tts_speed", "audio/wav"),
        json_recording(
            "tts_voices",
            200,
            json!([{ "id": "ava", "name": "Ava" }, { "id": "ben", "name": "Ben" }]),
        ),
        json_recording("error_auth", 401, error("the key was rejected")),
        json_recording("error_bad_request", 400, error("no such model")),
        json_recording("error_quota", 429, error("slow down")),
    ]
}

/// The folder of recordings the generated tests replay, written on first use
/// inside Cargo's target folder.
fn recordings() -> PathBuf {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("testkit_conformance");
            for recording in fixtures() {
                save(&folder, &recording, &test_context().credential).unwrap();
            }
            folder
        })
        .clone()
}

/// A folder that holds no recording at all.
fn no_recordings() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("testkit_no_recordings")
}

/// A text-to-speech provider whose voice list is fixed in code, as for an API
/// with no voices endpoint.
struct BuiltInVoices;

#[async_trait]
impl TtsProvider for BuiltInVoices {
    async fn synthesize(&self, _request: TtsRequest) -> Result<Speech, ProviderError> {
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::from_static(WAV),
            format: AudioFormat::Wav,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(vec![Voice {
            id: "ava".into(),
            name: "Ava".into(),
            languages: vec!["en".into()],
        }])
    }
}

mod full {
    use super::{Fake, Mode, recordings, stt_case, tts_case};

    speakmux_core::provider_conformance! {
        provider: |base_url, context| Fake::new(base_url, context, Mode::Full),
        recordings: recordings(),
        stt: stt_case(),
        tts: tts_case(),
        cap: [
            stt.sync,
            stt.language_hint,
            stt.language_detect,
            stt.prompt,
            stt.verbose,
            stt.word_timestamps,
            stt.confidence,
            tts.synthesis,
            tts.format_wav,
            tts.format_mp3,
            tts.format_opus,
            tts.format_pcm,
            tts.voices,
            tts.speed,
            common.error_mapping,
            common.quota_detection,
        ],
        unsupported: [tts.stream],
    }
}

mod limited {
    use super::{Fake, Mode, recordings, stt_case, tts_case};

    speakmux_core::provider_conformance! {
        provider: |base_url, context| Fake::new(base_url, context, Mode::Limited),
        recordings: recordings(),
        stt: stt_case(),
        tts: tts_case(),
        cap: [stt.sync],
        unsupported: [
            stt.language_hint,
            stt.prompt,
            stt.verbose,
            stt.word_timestamps,
            stt.live,
            stt.live_partials,
            tts.format_wav,
            tts.format_mp3,
            tts.format_opus,
            tts.format_pcm,
            tts.voices,
            tts.speed,
        ],
    }
}

/// A vendor whose PCM is at 16000 Hz, with a case that says so.
mod pcm_at_16k {
    use speakmux_core::testkit::TtsCase;

    use super::{Fake, Mode, recordings, tts_case};

    speakmux_core::provider_conformance! {
        provider: |base_url, context| Fake::new(base_url, context, Mode::Full).with_pcm_at(16_000),
        recordings: recordings(),
        tts: TtsCase { pcm_sample_rate: 16_000, ..tts_case() },
        cap: [tts.format_pcm],
        unsupported: [],
    }
}

/// The same vendor, refusing PCM: the refusal is asked for at its own rate.
mod pcm_at_16k_refused {
    use speakmux_core::testkit::TtsCase;

    use super::{Fake, Mode, tts_case};

    speakmux_core::provider_conformance! {
        provider: |base_url, context| {
            Fake::new(base_url, context, Mode::Limited).with_pcm_at(16_000)
        },
        recordings: super::recordings(),
        tts: TtsCase { pcm_sample_rate: 16_000, ..tts_case() },
        cap: [],
        unsupported: [tts.format_pcm],
    }
}

mod stt_only {
    use super::{Fake, Mode, recordings, stt_case};

    speakmux_core::provider_conformance! {
        provider: |base_url, context| Fake::new(base_url, context, Mode::Full),
        recordings: recordings(),
        stt: stt_case(),
        cap: [stt.sync, common.error_mapping],
        unsupported: [],
    }
}

mod tts_only {
    use super::{Fake, Mode, recordings, tts_case};

    speakmux_core::provider_conformance! {
        provider: |base_url, context| Fake::new(base_url, context, Mode::Full),
        recordings: recordings(),
        tts: tts_case(),
        cap: [tts.synthesis, common.error_mapping, common.quota_detection],
        unsupported: []
    }
}

mod built_in_voices {
    use super::{BuiltInVoices, no_recordings, tts_case};

    fn build(
        _base_url: url::Url,
        _context: speakmux_core::speech::ProviderContext,
    ) -> BuiltInVoices {
        BuiltInVoices
    }

    speakmux_core::provider_conformance! {
        provider: build,
        recordings: no_recordings(),
        tts: tts_case(),
        cap: [tts.voices],
        unsupported: [],
    }
}

fn forgetful(base_url: Url, context: ProviderContext) -> Fake {
    Fake::new(base_url, context, Mode::Forgetful)
}

fn full(base_url: Url, context: ProviderContext) -> Fake {
    Fake::new(base_url, context, Mode::Full)
}

#[test]
fn the_test_context_holds_a_placeholder_credential() {
    assert_eq!(
        test_context().credential.expose(),
        "speakmux-test-credential"
    );
}

#[test]
#[should_panic(expected = "stt.language_hint: the request did not carry the language `en`")]
fn language_hint_panics_when_the_provider_drops_the_language() {
    run(async {
        let server = replay_from(recordings(), "stt_language_hint").await;
        let provider = server.provider(forgetful);
        checks::stt_language_hint(&provider, &stt_case(), Some(&server)).await;
    });
}

#[test]
#[should_panic(expected = "stt.prompt: the request did not carry the prompt")]
fn prompt_panics_when_the_provider_drops_the_prompt() {
    run(async {
        let server = replay_from(recordings(), "stt_prompt").await;
        let provider = server.provider(forgetful);
        checks::stt_prompt(&provider, &stt_case(), Some(&server)).await;
    });
}

#[test]
#[should_panic(expected = "tts.speed: the request did not carry the speed 1.25")]
fn speed_panics_when_the_provider_drops_the_speed() {
    run(async {
        let server = replay_from(recordings(), "tts_speed").await;
        let provider = server.provider(forgetful);
        checks::tts_speed(&provider, &tts_case(), Some(&server)).await;
    });
}

#[test]
#[should_panic(expected = "cannot load the recording `stt_missing` from")]
fn replaying_a_recording_that_does_not_exist_panics() {
    run(replay_from(recordings(), "stt_missing"));
}

#[test]
#[should_panic(expected = "tts.voices: the call failed with an Upstream error: HTTP 404")]
fn voices_panics_when_the_provider_calls_out_and_nothing_is_recorded() {
    run(async {
        let server = replay_if_recorded(no_recordings(), "tts_voices").await;
        let provider = server.provider(full);
        checks::tts_voices(&provider, &tts_case()).await;
    });
}

#[test]
#[should_panic(
    expected = "stt.prompt: the call succeeded, but the capability is listed as unsupported"
)]
fn an_unsupported_check_panics_when_the_call_succeeds() {
    run(async {
        let server = replay_from(recordings(), "stt_prompt").await;
        let provider = server.provider(full);
        unsupported::stt_prompt(&provider, &stt_case(), &server).await;
    });
}

#[test]
#[should_panic(
    expected = "tts.speed: the call gave an Upstream error: HTTP 404, not an UnsupportedCapability error"
)]
fn an_unsupported_check_panics_on_another_error_kind() {
    run(async {
        let server = silent().await;
        let provider = server.provider(full);
        unsupported::tts_speed(&provider, &tts_case(), &server).await;
    });
}

#[test]
#[should_panic(expected = "tts.voices: a request was sent before the capability was refused")]
fn an_unsupported_check_panics_when_a_request_was_sent() {
    run(async {
        let server = silent().await;
        let provider =
            server.provider(|base_url, context| Fake::new(base_url, context, Mode::LateRefusal));
        unsupported::tts_voices(&provider, &tts_case(), &server).await;
    });
}
