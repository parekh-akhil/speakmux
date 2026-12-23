//! The gateway of the settings tests: run from `config.toml` in a folder
//! of its own, with fake services `alpha` and `beta`, and a browser signed
//! in to its admin API.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::{Provider, Providers};
use speakmux_core::speech::{
    ErrorKind, ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest,
    Voice,
};
use speakmux_server::admin::Admin;
use speakmux_server::{ConfigFile, ProviderHook, app, check};
use wiremock::MockServer;

use crate::server_common::{KEY, KEY_VARIABLE, Running, browser, client, env};
use crate::server_replay::{TRANSCRIPTIONS, form};

pub const PASSWORD: &str = "correct horse battery staple";
pub const PASTED: &str = "zq-pasted-alpha-key-9876";

/// A service that answers with its own name, or rejects every key.
struct Fake {
    name: &'static str,
    rejects: bool,
}

#[async_trait]
impl SttProvider for Fake {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        if self.rejects {
            return Err(ProviderError::new(ErrorKind::Auth, "zq rejected"));
        }
        Ok(Transcript {
            provider_requests: Vec::new(),
            text: self.name.to_owned(),
            language: None,
            duration_seconds: Some(3.0),
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
        })
    }
}

#[async_trait]
impl TtsProvider for Fake {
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

/// The configuration: two services, `alpha` and `beta`, tried in that
/// order by the route `listen`, and a service `local` whose key the tests
/// check against `local`.
pub fn text(local: &str) -> String {
    format!(
        "# The gateway of the settings tests. This comment stays.\n\
         [server]\nlisten = \"127.0.0.1:0\"\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [providers.alpha]\nkind = \"groq\" # the first one\ncredentials = [\"env:ZQ_ALPHA\"]\n\n\
         [providers.beta]\nkind = \"groq\"\ncredentials = [\"env:ZQ_BETA\"]\n\n\
         [providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{local}/v1\"\n\
         credentials = [\"env:ZQ_LOCAL\"]\n\n\
         # Transcription.\n[chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\n\
         targets = [\"alpha/whisper-large-v3-turbo\", \"beta/whisper-large-v3-turbo\"]\n"
    )
}

/// The hook that serves `alpha` and `beta` with fakes, at every reload.
fn hook(alpha_rejects: bool) -> ProviderHook {
    Arc::new(move |providers: Providers| {
        let fake = |name: &'static str, rejects: bool| {
            let fake = Arc::new(Fake { name, rejects });
            Provider {
                stt: Some(Arc::clone(&fake) as Arc<dyn SttProvider>),
                tts: Some(fake as Arc<dyn TtsProvider>),
            }
        };
        providers
            .with(
                "alpha",
                Strategy::Ordered,
                vec![fake("alpha", alpha_rejects)],
            )
            .with("beta", Strategy::Ordered, vec![fake("beta", false)])
    })
}

/// A gateway with the admin API, run from `config.toml` in a folder of its
/// own, and a browser signed in to it.
pub struct Gateway {
    pub server: Running,
    pub browser: reqwest::Client,
    pub folder: tempfile::TempDir,
    pub local: MockServer,
}

impl Gateway {
    pub async fn start() -> Self {
        Self::start_with(false, true).await
    }

    pub async fn start_with(alpha_rejects: bool, reloads: bool) -> Self {
        Self::start_from(alpha_rejects, reloads, "").await
    }

    /// The gateway of [`text`] with `more` written after it.
    pub async fn start_from(alpha_rejects: bool, reloads: bool, more: &str) -> Self {
        let local = MockServer::start().await;
        let text = format!("{}{more}", text(&local.uri()));
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("config.toml");
        std::fs::write(&config, &text).unwrap();
        let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
        let env = env(&[
            ("ZQ_ALPHA", "zq-alpha-key-0123456789"),
            ("ZQ_BETA", "zq-beta-key-0123456789"),
            ("ZQ_LOCAL", "zq-local-key-0123456789"),
            ("ZQ_ALPHA_ENV_2", "zq-alpha-env-key-2-abcd"),
        ]);
        let opened = Admin::open(store, false, Some(config)).unwrap();
        let code = opened.setup_code.clone().unwrap();
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let mut checked = check(file, &env)
            .unwrap()
            .with_provider_hook(hook(alpha_rejects));
        if reloads {
            checked = checked.reloads_with(Arc::new(env));
        }
        let state = checked.with_admin(opened.admin).ready().await.unwrap();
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
            local,
        }
    }

    pub fn config_path(&self) -> std::path::PathBuf {
        self.folder.path().join("config.toml")
    }

    pub fn file(&self) -> String {
        std::fs::read_to_string(self.config_path()).unwrap()
    }

    /// Who answered a transcription through the route `listen`.
    pub async fn heard(&self) -> String {
        let response = client()
            .post(self.server.url(TRANSCRIPTIONS))
            .header("authorization", format!("Bearer {KEY}"))
            .multipart(form(&[("model", "listen")]))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let body: Value = response.json().await.unwrap();
        body["text"].as_str().unwrap().to_owned()
    }

    pub async fn get(&self, path: &str) -> Value {
        let response = self
            .browser
            .get(self.server.url(&format!("/admin/api{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{path}");
        let text = response.text().await.unwrap();
        assert!(!text.contains(PASTED), "{path}: {text}");
        serde_json::from_str(&text).unwrap()
    }

    pub async fn post(&self, path: &str, body: &Value) -> reqwest::Response {
        self.browser
            .post(self.server.url(&format!("/admin/api{path}")))
            .json(body)
            .send()
            .await
            .unwrap()
    }

    pub async fn version(&self) -> String {
        self.get("/config").await["version"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// Saves `changes` from the version of the file now.
    pub async fn save(&self, changes: Value) -> reqwest::Response {
        let version = self.version().await;
        self.post(
            "/config/changes",
            &json!({ "version": version, "changes": changes }),
        )
        .await
    }
}
