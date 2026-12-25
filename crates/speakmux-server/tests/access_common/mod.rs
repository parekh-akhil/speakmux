//! A gateway with access keys for the tests of access keys: a fake `groq`,
//! the admin API, and a browser signed in to it.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use crate::server_common::{KEY, Running, browser, client, env};
use crate::server_replay::{TRANSCRIPTIONS, form};
use async_trait::async_trait;
use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::{Provider, Providers};
use speakmux_core::speech::{
    ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest, Voice,
};
use speakmux_server::admin::Admin;
use speakmux_server::{ConfigFile, ProviderHook, app, check};

pub const PASSWORD: &str = "correct horse battery staple";
pub const GROQ_VARIABLE: &str = "ZQ_GROQ";
pub const GROQ_KEY: &str = "zq-groq-key-0123456789";

/// A `groq` that hears and speaks the same words.
pub struct FakeGroq;

#[async_trait]
impl SttProvider for FakeGroq {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        Ok(Transcript {
            provider_requests: Vec::new(),
            text: "heard".to_owned(),
            language: Some("en".to_owned()),
            duration_seconds: Some(2.0),
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
        })
    }
}

#[async_trait]
impl TtsProvider for FakeGroq {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::from_static(b"spoken"),
            format: request.format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

/// The hook that serves `groq` with [`FakeGroq`], at every reload.
pub fn hook() -> ProviderHook {
    Arc::new(|providers: Providers| {
        let fake = Provider {
            stt: Some(Arc::new(FakeGroq) as Arc<dyn SttProvider>),
            tts: Some(Arc::new(FakeGroq) as Arc<dyn TtsProvider>),
        };
        providers.with("groq", Strategy::Ordered, vec![fake])
    })
}

/// The configuration with `auth` as its `[server.auth]` table.
pub fn text(auth: &str) -> String {
    format!(
        "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = 1048576\n\n\
         [server.auth]\n{auth}\n\n\
         [providers.groq]\ncredentials = [\"env:{GROQ_VARIABLE}\"]\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"groq/whisper-large-v3-turbo\"]\n"
    )
}

/// A gateway with the admin API, run from `config.toml` in a folder of its
/// own, and a browser signed in to it. Every secret a test made is kept,
/// and no answer of the admin API may hold one.
pub struct Gateway {
    pub server: Running,
    pub browser: reqwest::Client,
    pub folder: tempfile::TempDir,
    secrets: std::sync::Mutex<Vec<String>>,
}

impl Gateway {
    pub async fn start(auth: &str) -> Self {
        Self::start_with(auth, "", "", &[]).await
    }

    /// The same with `settings` in `[server]`, `rest` at the end of the
    /// configuration, and `pairs` in the environment.
    pub async fn start_with(
        auth: &str,
        settings: &str,
        rest: &str,
        pairs: &[(&str, &str)],
    ) -> Self {
        let text = text(auth).replacen("[server]\n", &format!("[server]\n{settings}\n"), 1) + rest;
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("config.toml");
        std::fs::write(&config, &text).unwrap();
        let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
        let mut env = env(pairs);
        env.insert(GROQ_VARIABLE.to_owned(), GROQ_KEY.to_owned());
        let opened = Admin::open(store, false, Some(config)).unwrap();
        let code = opened.setup_code.clone().unwrap();
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let state = check(file, &env)
            .unwrap()
            .with_provider_hook(hook())
            .reloads_with(Arc::new(env))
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
        Self {
            server,
            browser,
            folder,
            secrets: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The status of a transcription sent with `key`, or with none.
    pub async fn transcribe(&self, key: Option<&str>) -> u16 {
        let mut request = client()
            .post(self.server.url(TRANSCRIPTIONS))
            .multipart(form(&[("model", "listen")]));
        if let Some(key) = key {
            request = request.header("authorization", format!("Bearer {key}"));
        }
        request.send().await.unwrap().status().as_u16()
    }

    /// The text of `path` of the admin API, with no secret in it.
    pub async fn read_text(&self, path: &str) -> String {
        let response = self
            .browser
            .get(self.server.url(&format!("/admin/api{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{path}");
        let text = response.text().await.unwrap();
        self.holds_no_secret(path, &text);
        text
    }

    pub async fn read(&self, path: &str) -> Value {
        serde_json::from_str(&self.read_text(path).await).unwrap()
    }

    pub fn holds_no_secret(&self, path: &str, text: &str) {
        for secret in self.secrets.lock().unwrap().iter() {
            assert!(!text.contains(secret.as_str()), "{path}: {text}");
        }
        for secret in [KEY, GROQ_KEY, PASSWORD] {
            assert!(!text.contains(secret), "{path}: {text}");
        }
    }

    pub async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        body: &Value,
    ) -> reqwest::Response {
        self.browser
            .request(method, self.server.url(&format!("/admin/api{path}")))
            .json(body)
            .send()
            .await
            .unwrap()
    }

    /// Makes a key named `name`, and gives its number and the key.
    pub async fn make(&self, name: &str) -> (i64, String) {
        let answer = self
            .send(
                reqwest::Method::POST,
                "/access-keys",
                &json!({ "name": name }),
            )
            .await;
        assert_eq!(answer.status(), 201);
        let made: Value = answer.json().await.unwrap();
        let secret = made["secret"].as_str().unwrap().to_owned();
        assert!(secret.starts_with("smx_"), "{secret}");
        assert_eq!(made["key"]["last_four"], secret[secret.len() - 4..]);
        assert_eq!(made["key"]["on"], true);
        self.secrets.lock().unwrap().push(secret.clone());
        (made["key"]["id"].as_i64().unwrap(), secret)
    }

    pub async fn edit(&self, id: i64, body: &Value) -> reqwest::Response {
        self.send(reqwest::Method::PATCH, &format!("/access-keys/{id}"), body)
            .await
    }

    /// The apps of Activity, the newest first, once `count` requests are
    /// kept: the log writes in batches, a second apart at most.
    pub async fn apps(&self, count: usize) -> Vec<Value> {
        for _ in 0..100 {
            let page = self.read("/activity").await;
            let items = page["items"].as_array().unwrap().clone();
            if items.len() >= count {
                return items.iter().map(|item| item["app"].clone()).collect();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the usage log did not keep {count} requests");
    }

    pub async fn save(&self, changes: Value) -> reqwest::Response {
        let version = self.read("/config").await["version"].clone();
        self.send(
            reqwest::Method::POST,
            "/config/changes",
            &json!({ "version": version, "changes": changes }),
        )
        .await
    }
}
