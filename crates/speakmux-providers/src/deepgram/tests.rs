//! Unit tests of the Deepgram adapter against hand-written answers served by
//! the conformance kit's replay server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod answers;
mod errors;
mod stt;
mod tts;
mod voices;

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ProviderError, SttDetail, SttProvider, SttRequest, TtsRequest,
};
use speakmux_core::testkit::{Recording, ReplayServer, replay};

use super::{Deepgram, provider_at};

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
