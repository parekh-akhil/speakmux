//! Gateways whose entries are served by the adapters of the registry, each
//! pointed at a local server instead of its provider, and the checks that
//! nothing secret leaves such a gateway. Shared by the end-to-end tests of
//! Deepgram, Gemini, Gnani and OpenAI.
//!
//! Each test of those files captures the log, even when it does not read
//! it: a test that logs with no subscriber of its own while another test of
//! the same file runs can keep the other's lines from being written.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::sync::Arc;

use reqwest::Url;
use reqwest::multipart::Form;
use serde_json::Value;
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::{Provider, Providers};
use speakmux_core::speech::{Credential, ProviderContext, SttProvider, TtsProvider, http_client};
use speakmux_providers::{deepgram, gemini, gnani, groq, openai};
use speakmux_server::{ConfigFile, app, check};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request};

use crate::server_common::{KEY, KEY_VARIABLE, Running, client, env};
use crate::server_replay::{TRANSCRIPTIONS, answer, file, header, recording, with_fields};
use crate::server_speech::{RECORDED, SPEECH};

/// The variable of each provider's key in the configuration, and the key.
pub const GROQ: (&str, &str) = ("ZQ_GROQ_KEY", "zq-groq-key-5150");
pub const DEEPGRAM: (&str, &str) = ("ZQ_DEEPGRAM_KEY", "zq-deepgram-key-7a7a");
pub const GEMINI: (&str, &str) = ("ZQ_GEMINI_KEY", "zq-gemini-key-AIza0000");
pub const GNANI: (&str, &str) = ("ZQ_GNANI_KEY", "zq-gnani-key-6e6e");
pub const OPENAI: (&str, &str) = ("ZQ_OPENAI_KEY", "zq-openai-key-0a0a");

/// The start of every configuration: the gateway key, a port the system
/// chooses, a body limit of 1 MiB, no retries, and an entry for each of
/// `kinds`, named after its kind, with its key.
pub fn head(kinds: &[&str]) -> String {
    let entries: String = kinds
        .iter()
        .map(|kind| {
            let (variable, _) = key_of(kind);
            format!("[providers.{kind}]\ncredentials = [\"env:{variable}\"]\n\n")
        })
        .collect();
    format!(
        "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = 1048576\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [retry]\nenabled = false\n\n{entries}"
    )
}

/// The variable and the key of the provider `kind`.
fn key_of(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "groq" => GROQ,
        "deepgram" => DEEPGRAM,
        "gemini" => GEMINI,
        "gnani" => GNANI,
        "openai" => OPENAI,
        _ => panic!("no key for {kind}"),
    }
}

/// The context of an adapter: the gateway's HTTP client and `key`.
fn context(key: &str) -> ProviderContext {
    ProviderContext::new(http_client().unwrap(), Credential::new(key.into()))
}

/// One adapter on both sides.
fn both<P: SttProvider + TtsProvider + 'static>(adapter: P) -> Provider {
    let adapter = Arc::new(adapter);
    Provider {
        stt: Some(adapter.clone()),
        tts: Some(adapter),
    }
}

/// The address of `server` with `path`.
fn at(server: &MockServer, path: &str) -> Url {
    Url::parse(&format!("{}{path}", server.uri())).unwrap()
}

/// Groq's adapter, talking to `server`.
pub fn groq_at(server: &MockServer) -> Provider {
    both(groq::provider_at(at(server, "/v1"), context(GROQ.1)))
}

/// Deepgram's adapter, talking to `server`.
pub fn deepgram_at(server: &MockServer) -> Provider {
    both(deepgram::provider_at(
        at(server, "/v1"),
        context(DEEPGRAM.1),
    ))
}

/// Gemini's adapter, talking to `server`.
pub fn gemini_at(server: &MockServer) -> Provider {
    both(gemini::provider_at(
        at(server, "/v1beta"),
        context(GEMINI.1),
    ))
}

/// Gnani's adapter, talking to `server`.
pub fn gnani_at(server: &MockServer) -> Provider {
    both(gnani::provider_at(at(server, ""), context(GNANI.1)))
}

/// OpenAI's adapter, talking to `server`: speech to text only, as the
/// registry builds it.
pub fn openai_at(server: &MockServer) -> Provider {
    let adapter = openai::provider_at(at(server, "/v1"), context(OPENAI.1));
    Provider {
        stt: Some(Arc::new(adapter)),
        tts: None,
    }
}

/// A server in Groq's place: it answers a transcription as Groq answers a
/// wrong key, and a speech request with Groq's recorded speech when
/// `speaks`, else as Groq answers a wrong key.
pub async fn groq(speaks: bool) -> MockServer {
    let server = MockServer::start().await;
    let speech = if speaks { RECORDED } else { "error_auth" };
    for (endpoint, recorded) in [(TRANSCRIPTIONS, "error_auth"), (SPEECH, speech)] {
        let answered = Mock::given(method("POST")).and(path(endpoint));
        let answered = answered.respond_with(answer(&recording(recorded)));
        answered.mount(&server).await;
    }
    server
}

/// The gateway of `config`, with every key set, and each entry of `served`
/// served by its provider instead of the one the registry built.
pub async fn gateway(config: &str, served: Vec<(&'static str, Provider)>) -> Running {
    let file = ConfigFile {
        text: config,
        name: "config.toml",
    };
    let local = |providers: Providers| {
        served
            .into_iter()
            .fold(providers, |providers, (entry, provider)| {
                providers.with(entry, Strategy::Ordered, vec![provider])
            })
    };
    let state = check(file, &env(&[GROQ, DEEPGRAM, GEMINI, GNANI, OPENAI]))
        .unwrap()
        .with_providers(local)
        .ready()
        .await
        .unwrap();
    Running::serve(&state, app(state.clone())).await
}

/// The requests `server` received at `path`, in order.
pub async fn received_at(server: &MockServer, path: &str) -> Vec<Request> {
    let received = server.received_requests().await.unwrap();
    received
        .into_iter()
        .filter(|request| request.url.path() == path)
        .collect()
}

/// The value of the header `name` of `request`, as text.
pub fn sent_header(request: &Request, name: &str) -> String {
    let value = request.headers.get(name).unwrap();
    value.to_str().unwrap().to_owned()
}

/// What must never leave the gateway: the gateway key, every provider key,
/// the address of every provider server, and `more`.
pub fn secrets(servers: &[&MockServer], more: &[&str]) -> Vec<String> {
    let keys = [KEY, GROQ.1, DEEPGRAM.1, GEMINI.1, OPENAI.1];
    let addresses = servers.iter().map(|server| server.address().to_string());
    keys.iter()
        .chain(more)
        .map(|text| (*text).to_owned())
        .chain(addresses)
        .collect()
}

/// Checks that `text`, which `what` names, holds none of `secrets`.
pub fn holds_none(text: &str, secrets: &[String], what: &str) {
    for secret in secrets {
        assert!(
            !text.contains(secret.as_str()),
            "{what} holds {secret}: {text}"
        );
    }
}

/// Everything a client sees of `response`: its status, and its header
/// lines and body as text.
pub async fn seen(response: reqwest::Response) -> (u16, String) {
    let status = response.status().as_u16();
    let mut text: String = response
        .headers()
        .iter()
        .map(|(name, value)| format!("{name}: {}\n", String::from_utf8_lossy(value.as_bytes())))
        .collect();
    text.push_str(&String::from_utf8_lossy(&response.bytes().await.unwrap()));
    (status, text)
}

/// A WAV file of `samples` samples of silence: 16-bit mono PCM at 24000 Hz,
/// as Deepgram and Gemini give it by default.
pub fn wav(samples: u32) -> Vec<u8> {
    let data = samples * 2;
    let mut file = Vec::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16_u32.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&24_000_u32.to_le_bytes());
    file.extend_from_slice(&48_000_u32.to_le_bytes());
    file.extend_from_slice(&2_u16.to_le_bytes());
    file.extend_from_slice(&16_u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&data.to_le_bytes());
    file.resize(file.len() + data as usize, 0);
    file
}

/// The clip `clip` of `testdata/audio` at the root of the repository.
pub fn bytes_of(clip: &str) -> Vec<u8> {
    let audio = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/audio");
    std::fs::read(audio.join(clip)).unwrap()
}

/// A transcription form with the clip `clip` of `testdata/audio`, its type
/// told by its name, and the text fields `fields`.
pub fn transcription(clip: &str, fields: &[(&str, &str)]) -> Form {
    let part = file(bytes_of(clip), Some(clip), None);
    with_fields(Form::new().part("file", part), fields)
}

/// `base`, a JSON object, with the fields of the object `more` added.
pub fn merged(mut base: Value, more: Value) -> Value {
    let (Value::Object(base_fields), Value::Object(more)) = (&mut base, more) else {
        panic!("not two objects");
    };
    base_fields.extend(more);
    base
}

/// The body of `request`, read as JSON.
pub fn json_of(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap()
}

/// The query pairs of `request`, in order.
pub fn query(request: &Request) -> Vec<(String, String)> {
    let pairs = request.url.query_pairs();
    pairs
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect()
}

/// `expected` as owned pairs, to compare with [`query`].
pub fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = expected
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    owned.collect()
}

/// Checks that `response` is a success that `target`, a `provider/model`,
/// gave after `attempts`.
pub fn answered(response: &reqwest::Response, target: &str, attempts: &str) {
    assert_eq!(response.status().as_u16(), 200);
    let (provider, model) = target.split_once('/').unwrap();
    assert_eq!(header(response, "x-speakmux-provider").unwrap(), provider);
    assert_eq!(header(response, "x-speakmux-model").unwrap(), model);
    assert_eq!(header(response, "x-speakmux-attempts").unwrap(), attempts);
}

/// The voice list of `model` at `gateway`.
pub async fn voices_of(gateway: &Running, model: &str) -> Value {
    let listed = client()
        .get(gateway.url(&format!("/v1/audio/voices?model={model}")))
        .bearer_auth(KEY)
        .send()
        .await
        .unwrap();
    assert_eq!(listed.status().as_u16(), 200);
    listed.json().await.unwrap()
}
