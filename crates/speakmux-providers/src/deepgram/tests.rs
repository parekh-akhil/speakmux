//! Unit tests of the Deepgram adapter against hand-written answers served by
//! the conformance kit's replay server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod answers;
mod cases;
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

use super::{Deepgram, NATIVE, provider_at};

/// The speech-to-text model of the live tests.
pub(super) const MODEL: &str = "nova-3";

/// The speech model of the live tests.
const SPEECH_MODEL: &str = "aura-2";

/// The voice of the live tests: the first English voice of the table.
const SPEECH_VOICE: &str = "thalia-en";

/// The sentence the live speech tests speak.
const SPOKEN: &str = "This is a test.";

/// The prompt of the live prompt test: one term, so the one `keyterm` field
/// holds the prompt as it was sent.
const NAMES_PROMPT: &str = "Deshmukh";

/// The request field that carries a term of the prompt.
const PROMPT_FIELD: &str = "keyterm";

/// The note of the recording `error_quota`.
const QUOTA_NOTE: &str = "Not captured: built from the 429 answer of Deepgram's errors page \
     (https://developers.deepgram.com/docs/errors), its `err_code` and `err_msg` as given there \
     and its `request_id` as zeros. Deepgram documents no retry-after header.";

/// The start of a WAV file, used as the clip and as synthesized audio.
const WAV: &[u8] = b"RIFF\x24\x00\x00\x00WAVEfmt ";

/// The key of the kit's test context.
const CREDENTIAL: &str = "speakmux-test-credential";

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

/// The adapter, pointed at `server`.
fn provider(server: &ReplayServer) -> Deepgram {
    server.provider(provider_at)
}

fn stt_request() -> SttRequest {
    SttRequest {
        model: "nova-3".into(),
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
        model: "aura-2".into(),
        input: "Hello there.".into(),
        voice: "thalia-en".into(),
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

/// Field pairs as owned strings, to compare with `SeenRequest::fields`.
fn pairs(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    fields
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

/// An answer with one channel and one alternative, as Deepgram documents it.
fn listened() -> Value {
    json!({
        "metadata": { "request_id": "6f2b8d0e-0000-4000-8000-000000000001", "duration": 2.5 },
        "results": { "channels": [{
            "alternatives": [{
                "transcript": "hello there",
                "confidence": 0.98,
                "words": [
                    { "word": "hello", "start": 0.1, "end": 0.5, "confidence": 0.99,
                      "punctuated_word": "Hello" },
                    { "word": "there", "start": 0.5, "end": 0.9, "confidence": 0.97 },
                ],
            }],
        }],
        "utterances": [
            { "start": 0.1, "end": 0.9, "confidence": 0.98, "channel": 0,
              "transcript": "Hello there.", "words": [],
              "id": "6f2b8d0e-0000-4000-8000-000000000002" },
        ] },
    })
}

/// The answer of [`listened`] with `field` of the first channel set to
/// `value`.
fn with_channel(field: &str, value: Value) -> Value {
    let mut answer = listened();
    answer["results"]["channels"][0][field] = value;
    answer
}

/// Where the recordings of the English clips are kept.
pub(super) fn recordings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/deepgram/recordings")
}

/// Where the recordings of the Hindi clip are kept.
pub(super) fn hindi_recordings() -> PathBuf {
    recordings().join("hi")
}

/// Where the recordings of the Gujarati clip are kept.
pub(super) fn gujarati_recordings() -> PathBuf {
    recordings().join("gu")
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

/// A case of the clip `name` in `language`, whose prompt goes in `keyterm`.
fn case(name: &str, language: &str) -> SttCase {
    SttCase {
        prompt_field: Some(PROMPT_FIELD.to_owned()),
        ..SttCase::new(MODEL, clip(name), language)
    }
}

/// The short English clip.
pub(super) fn short_case() -> SttCase {
    case("en-weather.wav", "en")
}

/// The short Hindi clip.
pub(super) fn hindi_case() -> SttCase {
    case("hi-weather.wav", "hi")
}

/// The short Gujarati clip.
pub(super) fn gujarati_case() -> SttCase {
    case("gu-weather.wav", "gu")
}

/// The English clip of names, with a surname as the prompt.
pub(super) fn names_case() -> SttCase {
    SttCase {
        prompt: NAMES_PROMPT.to_owned(),
        ..case("en-names.wav", "en")
    }
}

/// The long English clip, for timings.
pub(super) fn long_case() -> SttCase {
    case("en-long.wav", "en")
}

/// One short English sentence, spoken by the first English voice, as WAV.
/// PCM is asked for at the kit's default rate, 24000 Hz, one Deepgram takes.
pub(super) fn speech_case() -> TtsCase {
    TtsCase::new(SPEECH_MODEL, SPEECH_VOICE, SPOKEN, AudioFormat::Wav)
}

/// The answer Deepgram documents for a rate limit: status 429 with the
/// `err_code` and `err_msg` of its errors page. It is the recording
/// `error_quota`, which no live call produces. Its `request_id` is zeros, as
/// the scrubber leaves a captured one.
pub(super) fn documented_quota() -> Recording {
    let body = r#"{"err_code":"TOO_MANY_REQUESTS","err_msg":"Too many requests. Please try again later","request_id":"000000000000000000000000000000000000"}"#;
    Recording {
        name: "error_quota".to_owned(),
        status: 429,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Bytes::from_static(body.as_bytes()),
        note: Some(QUOTA_NOTE.to_owned()),
    }
}

/// The capabilities checked with the short English clip, and the error
/// answers.
mod short {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::short_case(),
        cap: [
            stt.sync,
            stt.language_hint,
            stt.language_detect,
            stt.confidence,
            stt.live,
            stt.live_partials,
            common.error_mapping,
            common.quota_detection,
            common.outbound_proxy,
        ],
        unsupported: [],
    }
}

/// The language hint and detection again, with the Hindi clip.
mod hindi {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::hindi_recordings(),
        stt: super::hindi_case(),
        cap: [stt.language_hint, stt.language_detect],
        unsupported: [],
    }
}

/// The language hint again, with the Gujarati clip. Deepgram does not detect
/// Gujarati, so detection has no Gujarati recording.
mod gujarati {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::gujarati_recordings(),
        stt: super::gujarati_case(),
        cap: [stt.language_hint],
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

/// Segment and word timings, with the long clip.
mod long {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::long_case(),
        cap: [stt.verbose, stt.word_timestamps],
        unsupported: [],
    }
}

/// Speech: synthesis, the four formats, the voice list, the speaking speed
/// and streaming, all with the first English voice of Aura-2.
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

/// Every model has a price the gateway can estimate a cost from: in US
/// dollars, per audio hour for speech to text and per million characters
/// for text to speech, with the page it was read from.
#[test]
fn cap_common_cost_estimate() {
    use speakmux_core::config::ChainKind;
    use speakmux_core::manifest::Kind;

    let manifest = crate::registry::manifest("deepgram").unwrap();
    assert!(!manifest.models.is_empty());
    for model in &manifest.models {
        let side = match model.kind {
            Kind::Stt => ChainKind::Stt,
            Kind::Tts => ChainKind::Tts,
        };
        let price = crate::registry::price("deepgram", side, &model.id, crate::registry::PRICED_ON)
            .unwrap();
        assert!(price.source.starts_with("https://"), "{}", model.id);
        let cost = match model.kind {
            Kind::Stt => crate::registry::cost(price, Kind::Stt, Some(3_600.0), None),
            Kind::Tts => crate::registry::cost(price, Kind::Tts, None, Some(1_000_000)),
        };
        let cost = cost.unwrap();
        assert!((cost - price.amount).abs() < 1e-12, "{}", model.id);
    }

    // A live session costs more, and more again without a language.
    for (names_language, amount) in [(true, 0.288), (false, 0.348)] {
        let day = crate::registry::PRICED_ON;
        let live = crate::registry::live_price("deepgram", "nova-3", day, names_language);
        let cost = crate::registry::cost(live.unwrap(), Kind::Stt, Some(3_600.0), None).unwrap();
        assert!((cost - amount).abs() < 1e-12, "{cost}");
    }

    // Key terms cost more: a request with a prompt adds their rate.
    let heard = crate::registry::price(
        "deepgram",
        ChainKind::Stt,
        "nova-3",
        crate::registry::PRICED_ON,
    )
    .unwrap();
    let prompted = speakmux_core::manifest::Billed {
        kind: Kind::Stt,
        audio_seconds: Some(3_600.0),
        characters: None,
        tokens: None,
        prompted: true,
    };
    let cost = heard.estimate(&prompted, 0.0).unwrap().usd;
    assert!((cost - 0.336).abs() < 1e-12, "{cost}");
}

#[tokio::test]
async fn cap_common_passthrough() {
    passes_through(NATIVE, "authorization", "Token zq-provider-key").await;
}
