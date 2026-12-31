//! A gateway with a voice agent whose speech models play scripts and whose
//! language model is a server that answers as the chat completions API is
//! documented to. Shared by the tests of conversations.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use speakmux_core::speech::{ErrorKind, ProviderError, SttProvider, SttRequest, Transcript};
use speakmux_core::testkit::{Beat, ScriptedSpeech};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::server_live::{Client, Gateway};

/// How long the audio of one piece plays in these tests, in milliseconds.
pub const PLAYS: u64 = 500;

/// Half a second of speech at the rate of the gateway.
pub fn speech() -> Beat {
    let mut file = b"RIFF\xff\xff\xff\xffWAVEfmt ".to_vec();
    file.extend(16_u32.to_le_bytes());
    file.extend([1, 0, 1, 0]);
    file.extend(24_000_u32.to_le_bytes());
    file.extend(48_000_u32.to_le_bytes());
    file.extend([2, 0, 16, 0]);
    file.extend(b"data\xff\xff\xff\xff");
    file.extend([9; 24_000]);
    Beat::audio(&file)
}

/// A transcriber of clips, which has no live transcription.
#[derive(Default)]
pub struct Clips {
    pub answers: Mutex<VecDeque<Result<&'static str, ErrorKind>>>,
    pub heard: Mutex<Vec<SttRequest>>,
}

#[async_trait]
impl SttProvider for Clips {
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        self.heard.lock().unwrap().push(request);
        let answer = self.answers.lock().unwrap().pop_front();
        answer
            .unwrap_or(Err(ErrorKind::UnsupportedCapability))
            .map(|text| Transcript {
                text: text.to_owned(),
                language: None,
                duration_seconds: None,
                segments: Vec::new(),
                words: Vec::new(),
                confidence: None,
                tokens: None,
                provider_requests: Vec::new(),
            })
            .map_err(|kind| ProviderError::new(kind, "scripted"))
    }
}

/// A language model that gives each of `answers` once, in order.
pub async fn model(answers: impl IntoIterator<Item = ResponseTemplate>) -> MockServer {
    let server = MockServer::start().await;
    for answer in answers {
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(answer)
            .up_to_n_times(1)
            .mount(&server)
            .await;
    }
    server
}

/// An answer of the language model in these pieces.
pub fn writes(pieces: &[&str]) -> ResponseTemplate {
    let mut body = String::new();
    for piece in pieces {
        let chunk = json!({ "choices": [{ "index": 0, "delta": { "content": piece } }] });
        body.push_str(&format!("data: {chunk}\n\n"));
    }
    body.push_str("data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n");
    body.push_str("data: [DONE]\n\n");
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

/// The conversation the language model was given the last time, without what
/// it is always told.
pub async fn asked(model: &MockServer) -> Vec<(String, String)> {
    let requests = model.received_requests().await.unwrap();
    let body: Value = requests.last().unwrap().body_json().unwrap();
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "system");
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    messages[1..]
        .iter()
        .map(|message| (text(&message["role"]), text(&message["content"])))
        .collect()
}

pub fn agent(model: &MockServer) -> String {
    format!(
        "[agents.helper]\nlisten = \"listen\"\nspeak = \"second/aura-2\"\nvoice = \"zq-voice\"\n\
         instructions = \"zq-owner sells shoes.\"\n\
         llm = {{ base_url = \"{}/v1\", model = \"m\" }}\n",
        model.uri()
    )
}

pub async fn gateway(
    hear: Arc<dyn SttProvider>,
    speak: &Arc<ScriptedSpeech>,
    model: &MockServer,
) -> Gateway {
    let extra = agent(model).replace("second/aura-2", "speak");
    let extra = format!(
        "[chains.speak]\nkind = \"tts\"\ndeadline_ms = 9000\n\n\
         [[chains.speak.steps]]\ntargets = [\"second/aura-2-thalia-en\"]\n\n{extra}"
    );
    let unused = Arc::new(Clips::default());
    Gateway::played_by([hear, unused], speak, "", &extra).await
}

pub async fn talk(gateway: &Gateway) -> Client {
    Client::open(&gateway.server, "?model=helper", &[])
        .await
        .unwrap()
}

/// The events up to the next one of the type `last`.
pub async fn until(client: &mut Client, last: &str) -> Vec<Value> {
    let mut events = Vec::new();
    loop {
        let event = client.next().await;
        let done = event["type"] == last;
        events.push(event);
        if done {
            return events;
        }
        assert!(events.len() < 500, "no {last}: {events:?}");
    }
}

pub fn kinds(events: &[Value]) -> Vec<&str> {
    let mut kinds: Vec<_> = events
        .iter()
        .map(|event| event["type"].as_str().unwrap())
        .collect();
    kinds.dedup();
    kinds
}

/// The bytes of the audio in `events`.
pub fn audio(events: &[Value]) -> usize {
    events
        .iter()
        .filter(|event| event["type"] == "response.output_audio.delta")
        .map(|event| STANDARD.decode(event["delta"].as_str().unwrap()).unwrap())
        .map(|audio| audio.len())
        .sum()
}

/// `ms` of a tone at 24 kHz, or of silence at a `level` of 0.
pub fn sound(ms: usize, level: i16) -> Vec<u8> {
    (0..ms * 24)
        .flat_map(|at| (if at / 20 % 2 == 0 { level } else { -level }).to_le_bytes())
        .collect()
}
