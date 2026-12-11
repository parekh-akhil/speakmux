//! Groq's conformance tests, replayed from the answers in `recordings/`, and
//! the cases they share with the live tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod recorded;

use std::fs;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use speakmux_core::speech::{AudioFormat, AudioInput};
use speakmux_core::testkit::SttCase;

/// The model the recordings were made with.
pub(super) const MODEL: &str = "whisper-large-v3";

/// Groq's other transcription model. The live tests call it too.
pub(super) const TURBO_MODEL: &str = "whisper-large-v3-turbo";

/// The words a prompt should help the model spell, spoken in `en-names.wav`.
const NAMES_PROMPT: &str = "Priya Deshmukh, Ahmedabad.";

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

/// The capabilities checked with the short English clip.
mod short {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::short_case(super::MODEL),
        cap: [stt.sync, stt.language_hint, common.error_mapping, common.quota_detection],
        unsupported: [],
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
