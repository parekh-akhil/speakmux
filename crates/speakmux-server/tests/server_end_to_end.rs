//! The whole gateway as `speakmux serve` runs it: the text of a
//! configuration is handed to [`serve`], the address is read from the log
//! as a user reads it, and a client calls the endpoints over HTTP. Only the
//! two providers are stand-ins: local servers that give Groq's recorded
//! answers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod server_speech;

use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::{RequestBuilder, Response};
use serde_json::{Value, json};
use server_common::{KEY, KEY_VARIABLE, client, env, error_answer, server_config};
use server_replay::{STT_MODEL, TRANSCRIPTIONS, answer, form, header, recording};
use server_speech::{RECORDED, SPEECH, recorded_audio};
use speakmux_server::{ConfigFile, ServeError, serve};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio::task::{JoinHandle, LocalSet, spawn_local};
use tracing::subscriber::DefaultGuard;
use wiremock::matchers::{header as sends, method, path};
use wiremock::{Mock, MockServer};

const TTS_MODEL: &str = "canopylabs/orpheus-v1-english";
const FIRST_KEY: &str = "zq-first-key";
const SECOND_KEY: &str = "zq-second-key";

/// The longest the test waits for the server to start or to stop.
const BOUND: Duration = Duration::from_secs(10);

/// A provider that answers every request as Groq answers a wrong key.
async fn rejecting() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(answer(&recording("error_auth")))
        .mount(&server)
        .await;
    server
}

/// A provider that answers both endpoints to requests with its own key, and
/// anything else with 404.
async fn working() -> MockServer {
    let server = MockServer::start().await;
    for (endpoint, recorded) in [(TRANSCRIPTIONS, "stt_sync"), (SPEECH, RECORDED)] {
        Mock::given(method("POST"))
            .and(path(endpoint))
            .and(sends("authorization", format!("Bearer {SECOND_KEY}")))
            .respond_with(answer(&recording(recorded)))
            .mount(&server)
            .await;
    }
    server
}

/// Two entries that serve the same models, and a chain of each kind that
/// tries `first`, then `second`.
fn text(first: &MockServer, second: &MockServer) -> String {
    let entry = |name: &str, uri: String, variable: &str| {
        format!(
            "[providers.{name}]\nkind = \"openai_compatible\"\nbase_url = \"{uri}/v1\"\n\
             credentials = [\"env:{variable}\"]\nstt_models = [\"{STT_MODEL}\"]\n\
             tts_models = [\"{TTS_MODEL}\"]\n\n"
        )
    };
    let chain = |name: &str, kind: &str, model: &str| {
        format!(
            "[chains.{name}]\nkind = \"{kind}\"\ndeadline_ms = 20000\n\n\
             [[chains.{name}.steps]]\ntargets = [\"first/{model}\", \"second/{model}\"]\n\n"
        )
    };
    [
        format!(
            "[server]\nlisten = \"127.0.0.1:0\"\n\n\
             [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n"
        ),
        entry("first", first.uri(), "ZQ_FIRST"),
        entry("second", second.uri(), "ZQ_SECOND"),
        chain("listen", "stt", STT_MODEL),
        chain("speak", "tts", TTS_MODEL),
    ]
    .concat()
}

/// The log, in memory.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Log {
    /// The log of everything on this thread for as long as the guard lives.
    /// The tests run on one thread, so the server logs through it too.
    fn capture() -> (Self, DefaultGuard) {
        let log = Self::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .finish();
        (log, tracing::subscriber::set_default(subscriber))
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    /// The address of the line that says where the server listens, once it
    /// is written.
    async fn address(&self) -> SocketAddr {
        let found = async {
            loop {
                let text = self.text();
                let line = text.lines().find(|line| line.contains("is listening"));
                if let Some((_, address)) = line.and_then(|line| line.split_once("address=")) {
                    return address.trim().parse().unwrap();
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(BOUND, found)
            .await
            .expect("the server did not say where it listens")
    }
}

/// The running gateway, and a client with its key.
struct Gateway {
    address: SocketAddr,
    stop: oneshot::Sender<()>,
    ended: JoinHandle<Result<(), ServeError>>,
    http: reqwest::Client,
}

impl Gateway {
    async fn start(text: String, log: &Log) -> Self {
        let (stop, stopped) = oneshot::channel();
        // `serve` runs where it is called: its future is not `Send`.
        let ended = spawn_local(async move {
            let secrets = env(&[("ZQ_FIRST", FIRST_KEY), ("ZQ_SECOND", SECOND_KEY)]);
            let file = ConfigFile {
                text: &text,
                name: "config.toml",
            };
            serve(file, &secrets, async {
                let _ = stopped.await;
            })
            .await
        });
        Self {
            address: log.address().await,
            stop,
            ended,
            http: client(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }

    async fn send(&self, request: RequestBuilder) -> Response {
        let request = request.header("authorization", format!("Bearer {KEY}"));
        request.send().await.unwrap()
    }

    async fn get(&self, path: &str) -> Value {
        let response = self.send(self.http.get(self.url(path))).await;
        assert_eq!(response.status().as_u16(), 200, "{path}");
        response.json().await.unwrap()
    }

    /// Sends the clip to the chain `listen`, checks the transcript and that
    /// `second` gave it, and returns the attempts.
    async fn transcribe(&self) -> String {
        let request = self.http.post(self.url(TRANSCRIPTIONS));
        let response = self
            .send(request.multipart(form(&[("model", "listen")])))
            .await;
        let attempts = answered_by_second(&response, STT_MODEL);
        let body: Value = response.json().await.unwrap();
        let heard = body["text"].as_str().unwrap();
        assert_eq!(heard.trim(), "What is the weather in Mumbai today?");
        attempts
    }

    /// Asks the chain `speak` for speech, checks the audio and that
    /// `second` gave it, and returns the attempts.
    async fn speak(&self) -> String {
        let body = json!({ "model": "speak", "input": "Good morning.", "voice": "troy" });
        let response = self
            .send(self.http.post(self.url(SPEECH)).json(&body))
            .await;
        let attempts = answered_by_second(&response, TTS_MODEL);
        assert_eq!(header(&response, "content-type").unwrap(), "audio/wav");
        assert_eq!(response.bytes().await.unwrap(), recorded_audio());
        attempts
    }

    /// Tells the server to stop and checks that it ends well, with its port
    /// closed.
    async fn stop(self) {
        // Closes the connections the client keeps open.
        drop(self.http);
        self.stop.send(()).unwrap();
        let ended = tokio::time::timeout(BOUND, self.ended).await;
        ended
            .expect("the server did not stop")
            .unwrap()
            .expect("the server ended with an error");
        assert!(TcpStream::connect(self.address).await.is_err());
    }
}

/// Checks that the headers of `response` name `second` and `model` as the
/// target that answered, and returns the attempts they list.
fn answered_by_second(response: &Response, model: &str) -> String {
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(header(response, "x-speakmux-provider").unwrap(), "second");
    assert_eq!(header(response, "x-speakmux-model").unwrap(), model);
    let latency = header(response, "x-speakmux-latency-ms").unwrap();
    assert!(latency.parse::<u64>().is_ok(), "{latency}");
    header(response, "x-speakmux-attempts").unwrap()
}

/// Checks that the lists hold what the configuration names and no more.
async fn lists_match_the_configuration(gateway: &Gateway) {
    let models = gateway.get("/v1/models").await;
    let listed: Vec<Value> = models["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|model| json!([model["id"], model["owned_by"], model["speakmux"]["kinds"]]))
        .collect();
    let expected = [
        json!(["listen", "speakmux", ["stt"]]),
        json!(["speak", "speakmux", ["tts"]]),
        json!([format!("first/{TTS_MODEL}"), "first", ["tts"]]),
        json!([format!("first/{STT_MODEL}"), "first", ["stt"]]),
        json!([format!("second/{TTS_MODEL}"), "second", ["tts"]]),
        json!([format!("second/{STT_MODEL}"), "second", ["stt"]]),
    ];
    assert_eq!(listed, expected);

    // A server of this kind names no voices, and there are no aliases.
    assert_eq!(
        gateway.get("/v1/audio/voices?model=speak").await,
        json!({ "object": "list", "data": [
            { "target": format!("first/{TTS_MODEL}"), "voices": [] },
            { "target": format!("second/{TTS_MODEL}"), "voices": [] },
        ], "aliases": [] })
    );
}

/// The paths of the requests `server` received, in order. Each request
/// carries `key` and no other.
async fn received(server: &MockServer, key: &str) -> Vec<String> {
    let requests = server.received_requests().await.unwrap();
    let path = |request: &wiremock::Request| {
        let keys: Vec<_> = request.headers.get_all("authorization").iter().collect();
        assert_eq!(keys, [&format!("Bearer {key}")]);
        request.url.path().to_owned()
    };
    requests.iter().map(path).collect()
}

/// The key of the first provider is rejected, so each chain falls back to
/// the second once, and then sets the first aside: its next request goes to
/// the second alone.
#[tokio::test]
async fn a_client_is_served_through_the_running_gateway() {
    LocalSet::new().run_until(served()).await;
}

async fn served() {
    let (first, second) = (rejecting().await, working().await);
    let (log, _guard) = Log::capture();
    let gateway = Gateway::start(text(&first, &second), &log).await;

    let keyless = gateway.http.get(gateway.url("/v1/models"));
    error_answer(keyless.send().await.unwrap(), 401, "invalid_api_key").await;
    lists_match_the_configuration(&gateway).await;
    assert!(received(&first, FIRST_KEY).await.is_empty());
    assert!(received(&second, SECOND_KEY).await.is_empty());

    for (model, attempts) in [
        (
            STT_MODEL,
            [gateway.transcribe().await, gateway.transcribe().await],
        ),
        (TTS_MODEL, [gateway.speak().await, gateway.speak().await]),
    ] {
        let fallen_back = format!("first/{model} provider_auth, second/{model} ok");
        assert_eq!(attempts, [fallen_back, format!("second/{model} ok")]);
    }

    assert_eq!(received(&first, FIRST_KEY).await, [TRANSCRIPTIONS, SPEECH]);
    assert_eq!(
        received(&second, SECOND_KEY).await,
        [TRANSCRIPTIONS, TRANSCRIPTIONS, SPEECH, SPEECH]
    );
    gateway.stop().await;
    let log = log.text();
    assert!(log.contains("speakmux has stopped"), "{log}");
    assert!(!log.contains("zq-"), "{log}");
}

/// The connections are served with the settings of the configuration, not
/// with the defaults: headers that stop arriving are waited for 300
/// milliseconds, not ten seconds.
#[tokio::test]
async fn the_settings_of_the_configuration_hold_in_the_running_gateway() {
    let settled = async {
        let (log, _guard) = Log::capture();
        let text = server_config("header_read_timeout_ms = 300\n", "");
        let gateway = Gateway::start(text, &log).await;
        let mut stalled = TcpStream::connect(gateway.address).await.unwrap();
        stalled
            .write_all(b"GET /health HTTP/1.1\r\n")
            .await
            .unwrap();

        let mut answer = Vec::new();
        tokio::time::timeout(BOUND / 2, stalled.read_to_end(&mut answer))
            .await
            .expect("the connection was held longer than `header_read_timeout_ms`")
            .unwrap();
        gateway.stop().await;
    };
    LocalSet::new().run_until(settled).await;
}
