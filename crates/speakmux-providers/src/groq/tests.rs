//! Groq's conformance tests, replayed from the answers in `recordings/`, and
//! the cases they share with the live tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod recorded;

use std::fs;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use speakmux_core::speech::{AudioFormat, AudioInput};
use speakmux_core::testkit::{Recording, SttCase, TtsCase};

use super::NATIVE;
use crate::pass_through_check::passes_through;

/// The model the recordings were made with.
pub(super) const MODEL: &str = "whisper-large-v3";

/// Groq's other transcription model. The live tests call it too.
pub(super) const TURBO_MODEL: &str = "whisper-large-v3-turbo";

/// Groq's English speech model. The speech recordings were made with it.
pub(super) const ENGLISH_SPEECH_MODEL: &str = "canopylabs/orpheus-v1-english";

/// Groq's Arabic speech model. The live tests call it too.
pub(super) const ARABIC_SPEECH_MODEL: &str = "canopylabs/orpheus-arabic-saudi";

/// The sentence the speech checks send to the English model. It is short,
/// so the recorded audio is small.
const SPOKEN: &str = "This is a test.";

/// The same sentence in Arabic, for the Arabic model.
const SPOKEN_IN_ARABIC: &str = "\u{647}\u{630}\u{627} \u{627}\u{62e}\u{62a}\u{628}\u{627}\u{631}.";

/// The words a prompt should help the model spell, spoken in `en-names.wav`.
const NAMES_PROMPT: &str = "Priya Deshmukh, Ahmedabad.";

/// The note of the recording [`documented_quota`] builds.
const QUOTA_NOTE: &str = "Not captured: built from the error shape and the `retry-after` header in \
                          Groq's documentation, because the live tests do not provoke a rate \
                          limit. The message is the documentation's description of status 429.";

/// The folder of Groq's recordings.
pub(super) fn recordings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/groq/recordings")
}

/// The folder of the recordings made with the Hindi clip.
pub(super) fn hindi_recordings() -> PathBuf {
    recordings().join("hi")
}

/// A clip from `testdata/audio/` at the repository root.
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

/// A short English question, for a plain transcription and an English hint.
pub(super) fn short_case(model: &str) -> SttCase {
    SttCase::new(model, clip("en-weather.wav"), "en")
}

/// The same question in Hindi, for a hint that is not English.
pub(super) fn hindi_case() -> SttCase {
    SttCase::new(MODEL, clip("hi-weather.wav"), "hi")
}

/// A sentence with a personal name and a place, and a prompt that spells
/// them.
pub(super) fn names_case() -> SttCase {
    SttCase {
        prompt: NAMES_PROMPT.to_owned(),
        ..SttCase::new(MODEL, clip("en-names.wav"), "en")
    }
}

/// Two sentences, long enough to give several words and a duration.
pub(super) fn long_case() -> SttCase {
    SttCase::new(MODEL, clip("en-long.wav"), "en")
}

/// A short English sentence, spoken by a voice of the English model, as WAV:
/// the one format Groq returns.
pub(super) fn speech_case() -> TtsCase {
    TtsCase::new(ENGLISH_SPEECH_MODEL, "troy", SPOKEN, AudioFormat::Wav)
}

/// The same sentence in Arabic, spoken by a voice of the Arabic model.
pub(super) fn arabic_speech_case() -> TtsCase {
    TtsCase::new(
        ARABIC_SPEECH_MODEL,
        "fahad",
        SPOKEN_IN_ARABIC,
        AudioFormat::Wav,
    )
}

/// The answer Groq documents for a rate limit: status 429, the error shape of
/// its errors page and the `retry-after` header of its rate-limits page. It
/// is the recording `error_quota`, which no live call produces.
pub(super) fn documented_quota() -> Recording {
    let body = r#"{"error":{"message":"Too many requests were sent in a given timeframe.","type":"invalid_request_error"}}"#;
    Recording {
        name: "error_quota".to_owned(),
        status: 429,
        headers: vec![
            ("content-type".to_owned(), "application/json".to_owned()),
            ("retry-after".to_owned(), "2".to_owned()),
        ],
        body: Bytes::from_static(body.as_bytes()),
        note: Some(QUOTA_NOTE.to_owned()),
    }
}

/// The capabilities checked with the short English clip.
mod short {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::short_case(super::MODEL),
        cap: [
            stt.sync,
            stt.language_hint,
            common.error_mapping,
            common.quota_detection,
            common.outbound_proxy,
        ],
        unsupported: [stt.live, stt.live_partials],
    }
}

/// The language hint again, with the Hindi clip and its own recording.
mod hindi {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::hindi_recordings(),
        stt: super::hindi_case(),
        cap: [stt.language_hint],
        unsupported: [],
    }
}

/// The prompt, with the clip that holds names.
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

/// Synthesis, WAV output and the voice list of the English speech model, the
/// output formats Groq rejects, and the speaking speed Groq accepts and
/// ignores. The speed check sends the case's speed, 1.25.
mod speech {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        tts: super::speech_case(),
        cap: [tts.synthesis, tts.format_wav, tts.voices, common.outbound_proxy],
        unsupported: [
            tts.format_pcm,
            tts.format_mp3,
            tts.format_opus,
            tts.speed,
            tts.stream,
        ],
    }
}

/// The voice list again, for the Arabic speech model.
mod arabic_speech {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        tts: super::arabic_speech_case(),
        cap: [tts.voices],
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

    let manifest = crate::registry::manifest("groq").unwrap();
    assert!(!manifest.models.is_empty());
    for model in &manifest.models {
        let side = match model.kind {
            Kind::Stt => ChainKind::Stt,
            Kind::Tts => ChainKind::Tts,
        };
        let price =
            crate::registry::price("groq", side, &model.id, crate::registry::PRICED_ON).unwrap();
        assert!(price.source.starts_with("https://"), "{}", model.id);
        let cost = match model.kind {
            Kind::Stt => crate::registry::cost(price, Kind::Stt, Some(3_600.0), None),
            Kind::Tts => crate::registry::cost(price, Kind::Tts, None, Some(1_000_000)),
        };
        let cost = cost.unwrap();
        assert!((cost - price.amount).abs() < 1e-12, "{}", model.id);
        if model.kind == Kind::Stt {
            // A clip under 10 seconds is billed as 10 seconds.
            let short = crate::registry::cost(price, Kind::Stt, Some(4.0), None).unwrap();
            assert!((short - price.amount / 360.0).abs() < 1e-12, "{}", model.id);
        }
    }
}

#[tokio::test]
async fn cap_common_passthrough() {
    passes_through(NATIVE, "authorization", "Bearer zq-provider-key").await;
}
