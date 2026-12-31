//! A gateway whose live sessions play a script, and a client of its live
//! endpoint. Shared by the tests of live transcription.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::Provider;
use speakmux_core::speech::SttProvider;
use speakmux_core::testkit::{Cue, ScriptedLive, ScriptedSpeech};
use speakmux_server::admin::Admin;
use speakmux_server::{ConfigFile, app, check};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::server_common::{KEY, KEY_VARIABLE, Running, browser, env};

const PASSWORD: &str = "correct horse battery staple";
const VARIABLE: &str = "ZQ_DEEPGRAM_KEY";

/// The model the chain `listen` asks for, of Deepgram's manifest.
pub const MODEL: &str = "nova-3";

/// The longest any test waits for what should come much sooner.
pub const BOUND: Duration = Duration::from_secs(10);

/// A gateway with the chain `listen` over the entries `first` and `second`,
/// each played by a script.
pub struct Gateway {
    pub server: Running,
    browser: reqwest::Client,
    /// The cookie of the signed-in admin.
    pub cookie: String,
    _folder: tempfile::TempDir,
}

impl Gateway {
    /// One with `settings` in `[server]` and `extra` at the end of its file.
    pub async fn start(scripts: [&Arc<ScriptedLive>; 2], settings: &str, extra: &str) -> Self {
        let [first, second] = scripts.map(|script| script.clone() as Arc<dyn SttProvider>);
        let silent = Arc::new(ScriptedSpeech::new([]));
        Self::played_by([first, second], &silent, settings, extra).await
    }

    /// The same, with any two providers that hear and one that speaks for
    /// both entries.
    pub async fn played_by(
        hear: [Arc<dyn SttProvider>; 2],
        speak: &Arc<ScriptedSpeech>,
        settings: &str,
        extra: &str,
    ) -> Self {
        let text = format!(
            "[server]\nlisten = \"127.0.0.1:0\"\n{settings}\n\
             [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n[retry]\nenabled = false\n\n\
             [providers.first]\nkind = \"deepgram\"\ncredentials = [\"env:{VARIABLE}\"]\n\n\
             [providers.second]\nkind = \"deepgram\"\ncredentials = [\"env:{VARIABLE}\"]\n\n\
             [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
             [[chains.listen.steps]]\ntargets = [\"first/{MODEL}\"]\ndeadline_ms = 2000\n\n\
             [[chains.listen.steps]]\ntargets = [\"second/{MODEL}\"]\n\n{extra}"
        );
        let folder = tempfile::tempdir().unwrap();
        let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
        let opened = Admin::open(store, false, None).unwrap();
        let code = opened.setup_code.clone().unwrap();
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let played = |script: &Arc<dyn SttProvider>| {
            let provider = Provider {
                stt: Some(script.clone()),
                tts: Some(speak.clone()),
            };
            vec![provider]
        };
        let state = check(file, &env(&[(VARIABLE, "zq-deepgram-key")]))
            .unwrap()
            .with_providers(|providers| {
                providers
                    .with("first", Strategy::Ordered, played(&hear[0]))
                    .with("second", Strategy::Ordered, played(&hear[1]))
            })
            .with_admin(opened.admin)
            .ready()
            .await
            .unwrap();
        let server = Running::serve(&state, app(state.clone())).await;
        let browser = browser();
        let answer = browser
            .post(server.url("/admin/api/setup"))
            .json(&json!({ "code": code, "password": PASSWORD }))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 204);
        let cookie = answer.headers()["set-cookie"].to_str().unwrap();
        let cookie = cookie.split(';').next().unwrap().to_owned();
        Self {
            server,
            browser,
            cookie,
            _folder: folder,
        }
    }

    /// One whose `first` plays `sessions`, with `extra` in its file;
    /// `second` must not be called.
    pub async fn of(
        sessions: impl IntoIterator<Item = Vec<Cue>>,
        extra: &str,
    ) -> (Self, Arc<ScriptedLive>) {
        let script = Arc::new(ScriptedLive::new(sessions));
        let none = Arc::new(ScriptedLive::new([]));
        (Self::start([&script, &none], "", extra).await, script)
    }

    pub async fn read(&self, path: &str) -> Value {
        let url = self.server.url(&format!("/admin/api{path}"));
        let answer = self.browser.get(url).send().await.unwrap();
        answer.json().await.unwrap()
    }

    /// The newest row of the usage log, once it has one, with its attempts.
    pub async fn row(&self) -> (Value, Vec<Value>) {
        for _ in 0..100 {
            let page = self.read("/activity").await;
            if let Some(item) = page["items"].as_array().unwrap().first() {
                let detail = self.read(&format!("/activity/{}", item["id"])).await;
                return (item.clone(), detail["attempts"].as_array().unwrap().clone());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the usage log kept no request");
    }

    /// A client that has been told of its session.
    pub async fn client(&self) -> Client {
        Client::open(&self.server, "?intent=transcription", &[])
            .await
            .unwrap()
    }
}

/// A client of the live endpoint.
pub struct Client(WebSocketStream<MaybeTlsStream<TcpStream>>);

impl Client {
    /// Opens a session, or gives the status and the body of the refusal.
    pub async fn open(
        server: &Running,
        query: &str,
        headers: &[(&'static str, &str)],
    ) -> Result<Self, (u16, Value)> {
        let key = format!("Bearer {KEY}");
        let mut sent = vec![("authorization", key.as_str())];
        sent.extend_from_slice(headers);
        Self::open_at(server, &format!("/v1/realtime{query}"), &sent).await
    }

    /// Opens a session at `path` with nothing but `headers`.
    pub async fn open_at(
        server: &Running,
        path: &str,
        headers: &[(&'static str, &str)],
    ) -> Result<Self, (u16, Value)> {
        let mut request = format!("ws://{}{path}", server.addr)
            .into_client_request()
            .unwrap();
        let sent = request.headers_mut();
        for (name, value) in headers {
            sent.insert(*name, value.parse().unwrap());
        }
        let socket = match connect_async(request).await {
            Ok((socket, _)) => socket,
            Err(Error::Http(answer)) => {
                let body = answer.body().as_deref().unwrap_or_default();
                let body = serde_json::from_slice(body).unwrap_or(Value::Null);
                return Err((answer.status().as_u16(), body));
            }
            Err(error) => panic!("{error}"),
        };
        let mut client = Self(socket);
        assert_eq!(client.next().await["type"], "session.created");
        Ok(client)
    }

    /// The same client, whose session is open with `listen` and `input` as
    /// the other settings of its audio.
    pub async fn ready(mut self, input: Value) -> Self {
        self.update(input).await;
        assert_eq!(self.next().await["type"], "session.updated");
        self
    }

    pub async fn update(&mut self, mut input: Value) {
        if input["transcription"].is_null() {
            input["transcription"] = json!({ "model": "listen" });
        }
        self.send(json!({
            "type": "session.update",
            "session": { "type": "transcription", "audio": { "input": input } },
        }))
        .await;
    }

    pub async fn send(&mut self, message: Value) {
        self.send_raw(Message::text(message.to_string())).await;
    }

    pub async fn send_raw(&mut self, message: Message) {
        self.0.send(message).await.unwrap();
    }

    pub async fn audio(&mut self, audio: &[u8]) {
        self.send(json!({
            "type": "input_audio_buffer.append", "audio": STANDARD.encode(audio),
        }))
        .await;
    }

    pub async fn commit(&mut self) {
        self.send(json!({ "type": "input_audio_buffer.commit" }))
            .await;
    }

    /// The next event.
    pub async fn next(&mut self) -> Value {
        match self.message().await {
            Some(Message::Text(text)) => serde_json::from_str(text.as_str()).unwrap(),
            other => panic!("no event: {other:?}"),
        }
    }

    /// The next event, which must be an error: its code.
    pub async fn error(&mut self) -> String {
        let event = self.next().await;
        assert_eq!(event["type"], "error", "{event}");
        event["error"]["code"].as_str().unwrap().to_owned()
    }

    /// The code the gateway closes the session with, which must be next.
    /// The client answers it and waits for the end.
    pub async fn closed(mut self) -> u16 {
        match self.message().await {
            Some(Message::Close(Some(frame))) => {
                self.ended().await;
                frame.code.into()
            }
            other => panic!("not closed: {other:?}"),
        }
    }

    async fn message(&mut self) -> Option<Message> {
        let next = tokio::time::timeout(BOUND, self.0.next()).await;
        next.expect("the gateway said nothing").transpose().unwrap()
    }

    /// Closes the session as a client should, and waits until it is.
    pub async fn close(mut self) {
        self.0.close(None).await.unwrap();
        self.ended().await;
    }

    async fn ended(&mut self) {
        let ended = async { while let Some(Ok(_)) = self.0.next().await {} };
        tokio::time::timeout(BOUND, ended).await.unwrap();
    }
}
