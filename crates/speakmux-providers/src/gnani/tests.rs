//! Unit tests of the Gnani adapter against hand-written answers served by
//! the conformance kit's replay server, written from the shapes of Gnani's
//! pages, and the conformance tests against the answers its live tests saved.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod clone;
mod errors;
mod session;
mod stream;
mod stt;
mod tts;
mod voices;

use std::fs;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ProviderError, SttDetail, SttProvider, SttRequest, TtsRequest,
};
use speakmux_core::testkit::{Recording, ReplayServer, SttCase, TtsCase, replay};

use crate::pass_through_check::passes_through;

use super::{Gnani, NATIVE, provider_at};

/// The speech-to-text model of the tests.
pub(super) const MODEL: &str = "prisma-v3.0";

/// Gnani's older speech-to-text model.
pub(super) const OLDER_MODEL: &str = "prisma-v2.5";

/// The speech model of the tests.
pub(super) const SPEECH_MODEL: &str = "timbre-v3.0";

/// Gnani's older speech model.
pub(super) const OLDER_SPEECH_MODEL: &str = "timbre-v2.5";

/// The voice of the tests, the first of `timbre-v3.0`.
pub(super) const SPEECH_VOICE: &str = "Avinash";

/// A Gujarati voice of `timbre-v2.5`.
pub(super) const OLDER_SPEECH_VOICE: &str = "Falak";

/// The sentence the speech tests speak in English.
pub(super) const SPOKEN: &str = "This is a test.";

/// The same sentence in Hindi.
pub(super) const SPOKEN_IN_HINDI: &str = "\u{92f}\u{939} \u{90f}\u{915} \u{92a}\u{930}\u{940}\u{915}\u{94d}\u{937}\u{923} \u{939}\u{948}\u{964}";

/// The same sentence in Gujarati.
pub(super) const SPOKEN_IN_GUJARATI: &str =
    "\u{a86} \u{a8f}\u{a95} \u{aaa}\u{ab0}\u{ac0}\u{a95}\u{acd}\u{ab7}\u{aa3} \u{a9b}\u{ac7}.";

/// The prompt of the prompt test: one term, so `keyterms` holds the prompt
/// as it was sent.
const NAMES_PROMPT: &str = "Deshmukh";

/// The note of the recording `error_quota`.
const QUOTA_NOTE: &str = "Not captured: built from the gateway error shape and the code \
     `RATE_LIMITED` of the 429 answer on Gnani's errors page \
     (https://docs.gnani.ai/api/introduction/errors). The message is written for this recording, \
     not quoted from Gnani. Gnani says it sends no retry-after header.";

/// The form field that carries the language.
const LANGUAGE_FIELD: &str = "language_code";

/// The form field that carries the terms of the prompt.
const PROMPT_FIELD: &str = "keyterms";

/// The start of a WAV file, used as the clip.
const WAV: &[u8] = b"RIFF\x24\x00\x00\x00WAVEfmt ";

/// A hand-written answer with the given status, headers and body.
fn answer(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Recording {
    Recording {
        name: "handwritten".into(),
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: Bytes::copy_from_slice(body),
        note: None,
    }
}

/// A hand-written JSON answer.
fn json_answer(status: u16, body: &Value) -> Recording {
    answer(
        status,
        &[("content-type", "application/json")],
        body.to_string().as_bytes(),
    )
}

/// A transcription answer as Gnani's page shows it for `prisma-v3.0`.
fn transcribed(text: &str) -> Value {
    json!({
        "success": true,
        "request_id": "000000000000",
        "transcript": text,
        "model": MODEL,
        "detected_language_code": "hi-IN",
        "processing_time": 0.21,
        "end_to_end_latency": 0.35,
    })
}

/// The adapter, pointed at `server`.
fn provider(server: &ReplayServer) -> Gnani {
    server.provider(provider_at)
}

fn stt_request() -> SttRequest {
    SttRequest {
        model: MODEL.into(),
        audio: AudioInput {
            bytes: Bytes::from_static(WAV),
            format: AudioFormat::Wav,
        },
        language: None,
        prompt: None,
        detail: SttDetail::Text,
    }
}

fn tts_request() -> TtsRequest {
    TtsRequest {
        model: SPEECH_MODEL.into(),
        input: "Hello there.".into(),
        voice: SPEECH_VOICE.into(),
        language: None,
        format: AudioFormat::Wav,
        speed: None,
        instructions: None,
    }
}

/// The error a plain transcription gets when the server gives `recording`.
async fn transcription_error(recording: &Recording) -> ProviderError {
    let server = replay(recording).await;
    provider(&server)
        .transcribe(stt_request())
        .await
        .unwrap_err()
}

/// The clip `name` of `testdata/audio`.
fn clip(name: &str) -> AudioInput {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/audio")
        .join(name);
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("cannot read {name}: {error}"));
    AudioInput {
        bytes: Bytes::from(bytes),
        format: AudioFormat::Wav,
    }
}

/// A case of the clip `name` in `language`, as Gnani names it, with the
/// language and the prompt where Gnani reads them.
fn case(name: &str, language: &str) -> SttCase {
    SttCase {
        language_field: Some(LANGUAGE_FIELD.to_owned()),
        prompt_field: Some(PROMPT_FIELD.to_owned()),
        ..SttCase::new(MODEL, clip(name), language)
    }
}

/// A WAV clip of more than 30 seconds: the long English clip, 12.6 seconds,
/// three times over.
pub(super) fn long_clip() -> AudioInput {
    let once = clip("en-long.wav").bytes;
    let data = find(&once, b"data").expect("the clip has a data chunk");
    let header = &once[..data + 8];
    let samples = &once[data + 8..];
    let mut long = header.to_vec();
    for _ in 0..3 {
        long.extend_from_slice(samples);
    }
    let size = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
    let riff = size(long.len() - 8);
    long[4..8].copy_from_slice(&riff);
    long[data + 4..data + 8].copy_from_slice(&size(samples.len() * 3));
    AudioInput {
        bytes: Bytes::from(long),
        format: AudioFormat::Wav,
    }
}

/// Where `needle` first starts in `bytes`.
fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The short English clip.
pub(super) fn short_case() -> SttCase {
    case("en-weather.wav", "en-IN")
}

/// The short Hindi clip.
pub(super) fn hindi_case() -> SttCase {
    case("hi-weather.wav", "hi-IN")
}

/// The short Gujarati clip.
pub(super) fn gujarati_case() -> SttCase {
    case("gu-weather.wav", "gu-IN")
}

/// The English clip of names, with a surname as the prompt.
pub(super) fn names_case() -> SttCase {
    SttCase {
        prompt: NAMES_PROMPT.to_owned(),
        ..case("en-names.wav", "en-IN")
    }
}

/// Where the recordings of the English clip and sentence are kept, for
/// `prisma-v3.0` and `timbre-v3.0`, with those of the Hindi and Gujarati
/// clips and of the older models in `hi/`, `gu/` and `older/` below it.
pub(super) fn recordings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gnani/recordings")
}

/// The speed the speed check asks for: the fastest `timbre-v3.0` takes. The
/// kit's own, 1.25, is beyond it and would be refused before any call.
const FASTEST_SPEECH: f32 = 1.2;

/// One short English sentence, spoken by the first voice of `timbre-v3.0`,
/// as WAV. PCM is asked for at the kit's default rate, 24000 Hz.
pub(super) fn speech_case() -> TtsCase {
    TtsCase {
        speed: FASTEST_SPEECH,
        ..TtsCase::new(SPEECH_MODEL, SPEECH_VOICE, SPOKEN, AudioFormat::Wav)
    }
}

/// The answer Gnani documents for a rate limit: status 429 with the gateway
/// error shape and the code `RATE_LIMITED`. It is the recording
/// `error_quota`, which no live call produces.
pub(super) fn documented_quota() -> Recording {
    let body = r#"{"detail":{"error_code":"RATE_LIMITED","message":"Rate limit exceeded.","status_code":429}}"#;
    Recording {
        name: "error_quota".to_owned(),
        status: 429,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Bytes::from_static(body.as_bytes()),
        note: Some(QUOTA_NOTE.to_owned()),
    }
}

/// The capabilities checked with the short English clip, the error answers,
/// and what the adapter refuses before sending anything.
mod short {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::short_case(),
        cap: [
            stt.sync,
            stt.language_hint,
            stt.language_detect,
            stt.live,
            common.error_mapping,
            common.quota_detection,
            common.outbound_proxy,
        ],
        unsupported: [stt.verbose, stt.word_timestamps],
    }
}

/// The language hint and detection again, with the Hindi clip.
mod hindi {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings().join("hi"),
        stt: super::hindi_case(),
        cap: [stt.language_hint, stt.language_detect],
        unsupported: [],
    }
}

/// The language hint and detection again, with the Gujarati clip.
mod gujarati {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings().join("gu"),
        stt: super::gujarati_case(),
        cap: [stt.language_hint, stt.language_detect],
        unsupported: [],
    }
}

/// The prompt, sent as a key term, with the clip that holds names.
mod names {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::names_case(),
        cap: [stt.prompt],
        unsupported: [],
    }
}

/// The older models: a transcription with its language, and speech.
mod older {
    use speakmux_core::testkit::{SttCase, TtsCase};

    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings().join("older"),
        stt: SttCase {
            model: super::OLDER_MODEL.to_owned(),
            ..super::short_case()
        },
        tts: TtsCase {
            model: super::OLDER_SPEECH_MODEL.to_owned(),
            voice: super::OLDER_SPEECH_VOICE.to_owned(),
            ..super::speech_case()
        },
        cap: [stt.language_hint, tts.synthesis],
        unsupported: [],
    }
}

/// Speech: synthesis, the four formats, the voice list, the speaking speed
/// and speech as it is made, all with the first voice of `timbre-v3.0`.
mod speech {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        tts: super::speech_case(),
        cap: [
            tts.synthesis,
            tts.format_wav,
            tts.format_pcm,
            tts.format_mp3,
            tts.format_opus,
            tts.voices,
            tts.speed,
            tts.stream,
            common.outbound_proxy,
        ],
        unsupported: [],
    }
}

/// Every model has a price in rupees the gateway converts to dollars, with
/// the page it was read from.
#[test]
fn cap_common_cost_estimate() {
    use speakmux_core::config::ChainKind;
    use speakmux_core::manifest::Kind;

    let manifest = crate::registry::manifest("gnani").unwrap();
    assert_eq!(manifest.models.len(), 5);
    for model in &manifest.models {
        let side = match model.kind {
            Kind::Stt => ChainKind::Stt,
            Kind::Tts => ChainKind::Tts,
        };
        let price =
            crate::registry::price("gnani", side, &model.id, crate::registry::PRICED_ON).unwrap();
        assert!(price.source.starts_with("https://"), "{}", model.id);
        assert!(price.unit.in_rupees(), "{}", model.id);
        // At 100 rupees to the dollar: an hour of audio is 20 rupees, and a
        // million characters 1,800.
        let cost = match model.kind {
            Kind::Stt => crate::registry::cost(price, Kind::Stt, Some(3_600.0), None),
            Kind::Tts => crate::registry::cost(price, Kind::Tts, None, Some(1_000_000)),
        };
        let expected = match model.kind {
            Kind::Stt => 0.2,
            Kind::Tts => 18.0,
        };
        assert!((cost.unwrap() - expected).abs() < 1e-12, "{}", model.id);
    }
}

#[tokio::test]
async fn cap_common_passthrough() {
    passes_through(NATIVE, "x-api-key-id", "zq-provider-key").await;
}
