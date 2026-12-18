//! Unit tests of the Gemini adapter against hand-written answers served by
//! the conformance kit's replay server, and the conformance tests of what it
//! refuses.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod answers;
mod errors;
mod stt;
mod tts;
mod voices;

use std::fs;
use std::path::Path;

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ProviderError, SttDetail, SttProvider, SttRequest, TtsRequest,
};
use speakmux_core::testkit::{Recording, ReplayServer, SttCase, TtsCase, replay};

use super::{Gemini, provider_at};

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

/// One short English sentence, spoken by the voice of Google's example, as
/// WAV. PCM is asked for at the kit's default rate, 24000 Hz, Gemini's own.
pub(super) fn speech_case() -> TtsCase {
    TtsCase::new(SPEECH_MODEL, SPEECH_VOICE, SPOKEN, AudioFormat::Wav)
}

/// What the adapter refuses before sending anything. They need no recording.
mod conformance {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: concat!(env!("CARGO_MANIFEST_DIR"), "/src/gemini/recordings"),
        stt: super::short_case(),
        tts: super::speech_case(),
        cap: [],
        unsupported: [stt.verbose, tts.speed, tts.format_mp3, tts.format_opus],
    }
}
