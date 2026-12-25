//! Unit tests of the Gemini adapter against hand-written answers served by
//! the conformance kit's replay server, and the conformance tests of what it
//! refuses.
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

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ProviderError, SttDetail, SttProvider, SttRequest, TtsRequest,
};
use speakmux_core::testkit::{Recording, ReplayServer, SttCase, TtsCase, replay};

use crate::pass_through_check::passes_through;

use super::{Gemini, NATIVE, provider_at};

/// The speech-to-text model of the tests.
pub(super) const MODEL: &str = "gemini-3.5-transcribe";

/// The speech model of the tests.
pub(super) const SPEECH_MODEL: &str = "gemini-3.8-flash-tts";

/// Gemini's other speech model.
pub(super) const LITE_SPEECH_MODEL: &str = "gemini-3.8-flash-lite-tts";

/// The voice of the tests, the one of Google's example.
const SPEECH_VOICE: &str = "Kore";

/// The sentence the speech tests speak in English.
const SPOKEN: &str = "This is a test.";

/// The same sentence in Hindi.
const SPOKEN_IN_HINDI: &str = "\u{92f}\u{939} \u{90f}\u{915} \u{92a}\u{930}\u{940}\u{915}\u{94d}\u{937}\u{923} \u{939}\u{948}\u{964}";

/// The same sentence in Gujarati.
const SPOKEN_IN_GUJARATI: &str =
    "\u{a86} \u{a8f}\u{a95} \u{aaa}\u{ab0}\u{ac0}\u{a95}\u{acd}\u{ab7}\u{aa3} \u{a9b}\u{ac7}.";

/// The prompt of the live prompt test: one term, so the one
/// `custom_vocabulary` entry holds the prompt as it was sent.
const NAMES_PROMPT: &str = "Deshmukh";

/// The note of the recording `error_quota`.
const QUOTA_NOTE: &str = "Not captured: built from the error shape and the code `rate_limit_exceeded` \
     of the 429 answer on Google's errors page (https://ai.google.dev/gemini-api/docs/api-errors). \
     The message is written for this recording, not quoted from Google. Google documents no \
     retry-after header.";

/// The request field that carries the language.
const LANGUAGE_FIELD: &str = "generation_config.transcription_config.language_codes[]";

/// The request field that carries a term of the prompt.
const PROMPT_FIELD: &str = "generation_config.transcription_config.custom_vocabulary[]";

/// The start of a WAV file, used as the clip.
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
fn provider(server: &ReplayServer) -> Gemini {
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

/// A completed interaction whose one model output holds `content`.
fn interaction(content: &Value) -> Value {
    json!({
        "id": "interactions/abc123xyz",
        "status": "completed",
        "steps": [
            { "id": "step_000", "type": "user_input", "content": [{ "type": "text", "text": "x" }] },
            { "id": "step_001", "type": "model_output", "content": content },
        ],
    })
}

/// A completed interaction whose model output is `audio`, in base64.
fn spoken(audio: &[u8]) -> Value {
    interaction(&json!([
        { "type": "audio", "data": STANDARD.encode(audio), "mime_type": "audio/wav" },
    ]))
}

/// A transcription answer as Google's transcription page shows it: the text
/// `Hello world` and the timing of each word.
fn transcribed() -> Value {
    interaction(&json!([{
        "type": "text",
        "text": "Hello world",
        "annotations": [
            { "type": "word_info", "text": "Hello", "speaker": "spk_1",
              "start_offset": "0.100s", "end_offset": "0.400s" },
            { "type": "word_info", "text": "world", "speaker": "spk_1",
              "start_offset": "0.400s", "end_offset": "0.900s" },
        ],
    }]))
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

/// A case of the clip `name` in `language`, with the language and the prompt
/// where Gemini reads them.
fn case(name: &str, language: &str) -> SttCase {
    SttCase {
        language_field: Some(LANGUAGE_FIELD.to_owned()),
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

/// The long English clip, for word timings.
pub(super) fn long_case() -> SttCase {
    case("en-long.wav", "en")
}

/// Where the recordings of the English clip and sentence are kept, for the
/// transcription model and the first speech model.
pub(super) fn recordings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gemini/recordings")
}

/// The three clips of the same question, each with the folder of its
/// recordings: English, Hindi (`hi/`) and Gujarati (`gu/`).
pub(super) fn clips() -> [(SttCase, PathBuf); 3] {
    [
        (short_case(), recordings()),
        (hindi_case(), recordings().join("hi")),
        (gujarati_case(), recordings().join("gu")),
    ]
}

/// The English, Hindi and Gujarati sentence on both speech models, as WAV,
/// each with the folder of its recordings: those of the lite model are in
/// `lite/`, and the Hindi and Gujarati ones in `hi/` and `gu/` below.
pub(super) fn speech_cases() -> Vec<(TtsCase, PathBuf)> {
    let mut cases = Vec::new();
    for (model, dir) in [
        (SPEECH_MODEL, recordings()),
        (LITE_SPEECH_MODEL, recordings().join("lite")),
    ] {
        let languages = [
            (SPOKEN, dir.clone()),
            (SPOKEN_IN_HINDI, dir.join("hi")),
            (SPOKEN_IN_GUJARATI, dir.join("gu")),
        ];
        for (input, dir) in languages {
            let case = TtsCase::new(model, SPEECH_VOICE, input, AudioFormat::Wav);
            cases.push((case, dir));
        }
    }
    cases
}

/// One short English sentence, spoken by the voice of Google's example, as
/// WAV. PCM is asked for at the kit's default rate, 24000 Hz, Gemini's own.
pub(super) fn speech_case() -> TtsCase {
    TtsCase::new(SPEECH_MODEL, SPEECH_VOICE, SPOKEN, AudioFormat::Wav)
}

/// The answer Google documents for a rate limit: status 429 with the error
/// shape and the code of its errors page. It is the recording `error_quota`,
/// which no live call produces.
pub(super) fn documented_quota() -> Recording {
    let body = r#"{"error":{"code":"rate_limit_exceeded","message":"Rate limit exceeded."}}"#;
    Recording {
        name: "error_quota".to_owned(),
        status: 429,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Bytes::from_static(body.as_bytes()),
        note: Some(QUOTA_NOTE.to_owned()),
    }
}

/// The capabilities checked with the short English clip and the English
/// sentence on the first speech model, the error answers, and what the
/// adapter refuses before sending anything, which needs no recording.
mod conformance {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::short_case(),
        tts: super::speech_case(),
        cap: [
            stt.sync,
            stt.language_hint,
            tts.synthesis,
            tts.format_wav,
            tts.format_pcm,
            tts.voices,
            tts.stream,
            stt.live,
            stt.live_partials,
            common.error_mapping,
            common.quota_detection,
            common.outbound_proxy,
        ],
        unsupported: [stt.verbose, tts.speed, tts.format_mp3, tts.format_opus],
    }
}

/// A plain transcription and the language hint, with the Hindi clip.
mod hindi {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings().join("hi"),
        stt: super::hindi_case(),
        cap: [stt.sync, stt.language_hint],
        unsupported: [],
    }
}

/// A plain transcription and the language hint, with the Gujarati clip.
mod gujarati {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings().join("gu"),
        stt: super::gujarati_case(),
        cap: [stt.sync, stt.language_hint],
        unsupported: [],
    }
}

/// The prompt, sent as custom vocabulary, with the clip that holds names.
mod names {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::names_case(),
        cap: [stt.prompt],
        unsupported: [],
    }
}

/// Word timings, with the long clip.
mod long {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::long_case(),
        cap: [stt.word_timestamps],
        unsupported: [],
    }
}

/// The case of [`speech_cases`] at `index`, with the folder of its
/// recordings.
fn speech_at(index: usize) -> (TtsCase, PathBuf) {
    speech_cases().swap_remove(index)
}

/// WAV, PCM and streaming of the other five sentences of [`speech_cases`]: Hindi and
/// Gujarati on the first speech model, and all three on the lite model.
macro_rules! formats_of {
    ($($name:ident => $index:literal: $doc:literal),* $(,)?) => {
        $(
            #[doc = $doc]
            mod $name {
                speakmux_core::provider_conformance! {
                    provider: super::super::provider_at,
                    recordings: super::speech_at($index).1,
                    tts: super::speech_at($index).0,
                    cap: [tts.format_wav, tts.format_pcm, tts.stream],
                    unsupported: [],
                }
            }
        )*
    };
}

formats_of! {
    hindi_speech => 1: "The Hindi sentence on the first speech model.",
    gujarati_speech => 2: "The Gujarati sentence on the first speech model.",
    lite_speech => 3: "The English sentence on the lite speech model.",
    lite_hindi_speech => 4: "The Hindi sentence on the lite speech model.",
    lite_gujarati_speech => 5: "The Gujarati sentence on the lite speech model.",
}

/// Every model has a price per million tokens the gateway can estimate a
/// cost from, with the page it was read from; the speech models' prices
/// double on 2027-01-01. A recorded transcription's tokens give the cost of
/// what Google counted.
#[test]
fn cap_common_cost_estimate() {
    use speakmux_core::config::ChainKind;
    use speakmux_core::manifest::{Billed, Date, Kind};
    use speakmux_core::speech::Tokens;

    let manifest = crate::registry::manifest("gemini").unwrap();
    assert!(!manifest.models.is_empty());
    for model in &manifest.models {
        if let Some(price) = &model.live_price {
            assert!(price.source.starts_with("https://"), "{}", model.id);
            continue;
        }
        let side = match model.kind {
            Kind::Stt => ChainKind::Stt,
            Kind::Tts => ChainKind::Tts,
        };
        let price =
            crate::registry::price("gemini", side, &model.id, crate::registry::PRICED_ON).unwrap();
        assert!(price.source.starts_with("https://"), "{}", model.id);
        assert!(price.tokens.is_some(), "{}", model.id);
    }

    let heard = crate::registry::price(
        "gemini",
        ChainKind::Stt,
        "gemini-3.5-transcribe",
        Date::constant(2026, 12, 21),
    )
    .unwrap();
    let billed = Billed {
        kind: Kind::Stt,
        audio_seconds: Some(4.4),
        characters: None,
        tokens: Some(Tokens {
            audio_in: 109,
            text_in: 1,
            audio_out: 0,
            text_out: 8,
        }),
        prompted: false,
    };
    let estimate = heard.estimate(&billed, 0.0).unwrap();
    let expected = (109.0 * 2.0 + 8.0 * 12.0) / 1_000_000.0;
    assert!((estimate.usd - expected).abs() < 1e-15, "{}", estimate.usd);

    let rate = |day| {
        crate::registry::price("gemini", ChainKind::Tts, "gemini-3.8-flash-tts", day)
            .and_then(|price| price.tokens)
            .and_then(|rates| rates.audio_out)
    };
    assert_eq!(rate(Date::constant(2026, 12, 31)), Some(9.0));
    assert_eq!(rate(Date::constant(2027, 1, 1)), Some(18.0));
}

#[tokio::test]
async fn cap_common_passthrough() {
    passes_through(NATIVE, "x-goog-api-key", "zq-provider-key").await;
}
