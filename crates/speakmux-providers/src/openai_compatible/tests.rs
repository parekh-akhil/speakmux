//! Unit tests of the OpenAI-compatible adapter against hand-written responses
//! served by the conformance kit's replay server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod auth;
mod errors;
mod refusals;
mod shapes;
mod stt;
mod tts;

use bytes::Bytes;
use serde_json::Value;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ProviderError, SttDetail, SttProvider, SttRequest, TtsRequest,
};
use speakmux_core::testkit::{Recording, ReplayServer, replay};

use super::{OpenAiCompatible, VendorOptions};

/// The start of a WAV file, used as the clip and as synthesized audio.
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

/// The adapter with default options, pointed at `server`.
fn provider(server: &ReplayServer) -> OpenAiCompatible {
    provider_with(server, VendorOptions::default())
}

/// The adapter with `options`, pointed at `server`.
fn provider_with(server: &ReplayServer, options: VendorOptions) -> OpenAiCompatible {
    server.provider(|base_url, context| OpenAiCompatible::new(base_url, context, options))
}

fn stt_request() -> SttRequest {
    SttRequest {
        model: "whisper-test".into(),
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
        model: "speech-test".into(),
        input: "Hello there.".into(),
        voice: "ava".into(),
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

/// Whether `haystack` holds `needle`.
fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Field pairs as owned strings, to compare with `SeenRequest::fields`.
fn pairs(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    fields
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}
