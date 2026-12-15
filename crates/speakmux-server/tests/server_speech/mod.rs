//! A provider replaying Groq's recorded WAV answer to speech requests, the
//! JSON bodies the gateway sent it, and the requests a client of the speech
//! endpoint sends. Shared by the speech tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::time::Duration;

use serde_json::Value;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::server_common::{KEY, Running, client};
use crate::server_replay::{answer, recording};

/// The path of the endpoint, at the gateway and at a provider.
pub const SPEECH: &str = "/v1/audio/speech";

/// The recording of a speech answer: WAV audio.
pub const RECORDED: &str = "tts_format_wav";

/// A server that gives the recorded WAV to every speech request, each after
/// `delay`.
pub async fn speaking(delay: Duration) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(SPEECH))
        .respond_with(answer(&recording(RECORDED)).set_delay(delay))
        .mount(&server)
        .await;
    server
}

/// The recorded audio.
pub fn recorded_audio() -> Vec<u8> {
    recording(RECORDED).body.to_vec()
}

/// The JSON bodies of the speech requests `server` received.
pub async fn spoken(server: &MockServer) -> Vec<Value> {
    let received = server.received_requests().await.unwrap();
    received
        .iter()
        .filter(|request| request.url.path() == SPEECH)
        .map(|request| serde_json::from_slice(&request.body).unwrap())
        .collect()
}

/// Sends `body` as JSON to the speech endpoint of `gateway`, with the key.
pub async fn say(gateway: &Running, body: &Value) -> reqwest::Response {
    client()
        .post(gateway.url(SPEECH))
        .header("authorization", format!("Bearer {KEY}"))
        .json(body)
        .send()
        .await
        .unwrap()
}

/// Sends `body` as it is, with `content_type` when given, to the speech
/// endpoint of `gateway`, with the key.
pub async fn say_raw(
    gateway: &Running,
    body: impl Into<reqwest::Body>,
    content_type: Option<&str>,
) -> reqwest::Response {
    let request = client()
        .post(gateway.url(SPEECH))
        .header("authorization", format!("Bearer {KEY}"))
        .body(body);
    let request = match content_type {
        Some(content_type) => request.header("content-type", content_type),
        None => request,
    };
    request.send().await.unwrap()
}
