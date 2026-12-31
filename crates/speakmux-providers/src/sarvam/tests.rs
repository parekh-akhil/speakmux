//! Unit tests of the Sarvam adapter against hand-written answers served by
//! the conformance kit's replay server, written from the shapes of Sarvam's
//! pages, and the cases its live tests send. The conformance tests come with
//! the recordings of the first live run.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod errors;
mod stt;
mod tts;

use std::fs;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use serde_json::Value;
use speakmux_core::speech::{AudioFormat, AudioInput};
use speakmux_core::testkit::{Recording, ReplayServer, SttCase, TtsCase};

use crate::pass_through_check::passes_through;

use super::{NATIVE, Sarvam, provider_at};

/// The speech-to-text model of the tests.
pub(super) const MODEL: &str = "saaras:v4";

/// Sarvam's older speech-to-text model.
pub(super) const OLDER_MODEL: &str = "saaras:v3";

/// The speech model of the tests.
pub(super) const SPEECH_MODEL: &str = "bulbul:v4-flash";

/// Sarvam's older speech model.
pub(super) const OLDER_SPEECH_MODEL: &str = "bulbul:v3";

/// The voice of the tests, Sarvam's default for `bulbul:v4-flash`.
pub(super) const SPEECH_VOICE: &str = "shubh_enhi_ads";

/// Sarvam's default voice for `bulbul:v3`.
pub(super) const OLDER_SPEECH_VOICE: &str = "shubh";

/// The sentence the speech tests speak in English.
const SPOKEN: &str = "This is a test.";

/// The same sentence in Hindi.
pub(super) const SPOKEN_IN_HINDI: &str = "यह एक परीक्षण है।";

/// The same sentence in Gujarati.
pub(super) const SPOKEN_IN_GUJARATI: &str = "આ એક પરીક્ષણ છે.";

/// A hand-written answer with the given status, content type and body.
fn answer(status: u16, content_type: &str, body: &[u8]) -> Recording {
    Recording {
        name: "handwritten".into(),
        status,
        headers: vec![("content-type".to_owned(), content_type.to_owned())],
        body: Bytes::copy_from_slice(body),
        note: None,
    }
}

/// A hand-written JSON answer.
fn json_answer(status: u16, body: &Value) -> Recording {
    answer(status, "application/json", body.to_string().as_bytes())
}

/// The adapter, pointed at `server`.
fn provider(server: &ReplayServer) -> Sarvam {
    server.provider(provider_at)
}

/// A case of the clip `name` of `testdata/audio` in `language`, with the
/// language and the prompt where Sarvam reads them.
fn case(name: &str, language: &str) -> SttCase {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/audio")
        .join(name);
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("cannot read {name}: {error}"));
    let audio = AudioInput {
        bytes: Bytes::from(bytes),
        format: AudioFormat::Wav,
    };
    SttCase {
        language_field: Some("language_code".to_owned()),
        prompt_field: Some("keyterms".to_owned()),
        ..SttCase::new(MODEL, audio, language)
    }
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
        prompt: "Deshmukh".to_owned(),
        ..case("en-names.wav", "en-IN")
    }
}

/// One short English sentence in the default voice of `bulbul:v4-flash`, as
/// WAV.
pub(super) fn speech_case() -> TtsCase {
    TtsCase {
        speed_field: Some("pace".to_owned()),
        ..TtsCase::new(SPEECH_MODEL, SPEECH_VOICE, SPOKEN, AudioFormat::Wav)
    }
}

/// Where the live tests save the answers.
pub(super) fn recordings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sarvam/recordings")
}

/// Every model has a price in rupees the gateway converts to dollars, with
/// the page it was read from.
#[test]
fn cap_common_cost_estimate() {
    use speakmux_core::config::ChainKind;
    use speakmux_core::manifest::Kind;

    // At 100 rupees to the dollar, an hour of audio or a million characters.
    let expected = [
        (MODEL, 0.294),
        (OLDER_MODEL, 0.294),
        (SPEECH_MODEL, 20.0),
        (OLDER_SPEECH_MODEL, 30.0),
    ];
    let manifest = crate::registry::manifest("sarvam").unwrap();
    assert_eq!(manifest.models.len(), expected.len());
    for (model, expected) in manifest.models.iter().zip(expected) {
        assert_eq!(model.id, expected.0);
        let (side, seconds, characters) = match model.kind {
            Kind::Stt => (ChainKind::Stt, Some(3_600.0), None),
            Kind::Tts => (ChainKind::Tts, None, Some(1_000_000)),
        };
        let price =
            crate::registry::price("sarvam", side, &model.id, crate::registry::PRICED_ON).unwrap();
        assert!(price.source.starts_with("https://") && price.unit.in_rupees());
        let cost = crate::registry::cost(price, model.kind, seconds, characters).unwrap();
        assert!((cost - expected.1).abs() < 1e-9, "{}: {cost}", model.id);
    }
}

#[tokio::test]
async fn cap_common_passthrough() {
    passes_through(NATIVE, "api-subscription-key", "zq-provider-key").await;
}
