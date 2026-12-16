//! Providers that keep every request they are sent, and a gateway over
//! them, for the tests of voices and languages.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use speakmux_core::config::{ChainKind, Strategy};
use speakmux_core::routing::chain::{ModelInfo, Provider, Providers};
use speakmux_core::routing::limits::Limits;
use speakmux_core::speech::{
    ErrorKind, ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsField, TtsProvider,
    TtsRequest, Voice,
};
use speakmux_server::{ConfigFile, app, check};

use crate::server_common::{KEY, KEY_VARIABLE, Running, client, env};

const VARIABLE: &str = "ZQ_ENTRY_KEY";

/// Devanagari and Gujarati text, and text of Latin letters.
pub const HINDI: &str = "नमस्ते दुनिया";
pub const GUJARATI: &str = "નમસ્તે દુનિયા";
pub const ENGLISH: &str = "Hello there.";

/// An entry of the gateway with one model, `m`, on both sides. It keeps
/// what it is sent, has no place for a language in speech, and lists the
/// `languages` of its model and the `voices` it is given.
#[derive(Clone, Default)]
pub struct Heard {
    languages: &'static [&'static str],
    voices: &'static [&'static str],
    out_of_quota: bool,
    speech: Arc<Mutex<Vec<TtsRequest>>>,
    clips: Arc<Mutex<Vec<SttRequest>>>,
}

impl Heard {
    /// One whose model lists `languages`, for the chains that name it: a model
    /// named directly has the limits of the registry.
    pub fn speaks(languages: &'static [&'static str]) -> Self {
        Self {
            languages,
            ..Self::default()
        }
    }

    /// One whose model lists `voices`.
    pub fn offers(voices: &'static [&'static str]) -> Self {
        Self {
            voices,
            ..Self::default()
        }
    }

    /// One that fails every request for quota, to be tried again in 30 s.
    pub fn out_of_quota() -> Self {
        Self {
            out_of_quota: true,
            ..Self::default()
        }
    }

    /// The voice and the language of every speech request, in order.
    pub fn spoken(&self) -> Vec<(String, Option<String>)> {
        let requests = self.speech.lock().unwrap();
        requests
            .iter()
            .map(|request| (request.voice.clone(), request.language.clone()))
            .collect()
    }

    /// The language of every clip, in order.
    pub fn transcribed(&self) -> Vec<Option<String>> {
        let requests = self.clips.lock().unwrap();
        requests
            .iter()
            .map(|request| request.language.clone())
            .collect()
    }

    fn answer<T>(&self, value: T) -> Result<T, ProviderError> {
        if self.out_of_quota {
            let wait = Duration::from_secs(30);
            return Err(ProviderError::new(ErrorKind::Quota, "zq-quota").with_retry_after(wait));
        }
        Ok(value)
    }
}

#[async_trait]
impl TtsProvider for Heard {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let speech = Speech {
            audio: b"audio".to_vec().into(),
            format: request.format,
            ignored: request
                .language
                .iter()
                .map(|_| TtsField::Language)
                .collect(),
        };
        self.speech.lock().unwrap().push(request);
        self.answer(speech)
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        let voice = |id: &&str| Voice {
            id: (*id).to_owned(),
            name: (*id).to_owned(),
            languages: Vec::new(),
        };
        Ok(self.voices.iter().map(voice).collect())
    }
}

#[async_trait]
impl SttProvider for Heard {
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        self.clips.lock().unwrap().push(request);
        self.answer(Transcript {
            text: "heard".to_owned(),
            language: None,
            duration_seconds: None,
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
        })
    }
}

/// A chain `name` of `kind` with one step that holds `targets`, after the
/// settings `extra`.
pub fn chain(name: &str, kind: &str, targets: &[&str], extra: &str) -> String {
    format!(
        "[chains.{name}]\nkind = \"{kind}\"\ndeadline_ms = 20000\n{extra}\n\
         [[chains.{name}.steps]]\ntargets = {targets:?}\n\n"
    )
}

/// A gateway over `entries` by name, without retries, whose configuration
/// ends with `rest`: the chains, the aliases and the language settings.
pub async fn start(entries: &[(&str, &Heard)], rest: &str) -> Running {
    let tables: String = entries
        .iter()
        .map(|(name, _)| {
            format!(
                "[providers.{name}]\nkind = \"openai_compatible\"\n\
                 base_url = \"http://127.0.0.1:9/v1\"\ncredentials = [\"env:{VARIABLE}\"]\n\
                 stt_models = [\"m\"]\ntts_models = [\"m\"]\n\n"
            )
        })
        .collect();
    let text = format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [retry]\nenabled = false\n\n{tables}{rest}"
    );
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };
    let state = check(file, &env(&[(VARIABLE, "zq-entry-key")]))
        .unwrap()
        .with_providers(|providers| entries.iter().fold(providers, added))
        .ready()
        .await
        .unwrap();
    Running::serve(&state, app(state.clone())).await
}

/// `providers` with the entry `name` played by `heard`.
fn added(providers: Providers, (name, heard): &(&str, &Heard)) -> Providers {
    let adapter = Arc::new((*heard).clone());
    let provider = Provider {
        stt: Some(adapter.clone()),
        tts: Some(adapter),
    };
    let model = |kind| ModelInfo {
        id: "m".to_owned(),
        kind,
        limits: Limits {
            languages: heard.languages.iter().map(|&code| code.into()).collect(),
            ..Limits::default()
        },
    };
    providers
        .with(name, Strategy::Ordered, vec![provider])
        .with_model(name, model(ChainKind::Stt))
        .with_model(name, model(ChainKind::Tts))
}

/// The answer to `GET /v1/audio/voices` for `model`, which must be a
/// success.
pub async fn voices(gateway: &Running, model: &str) -> Value {
    let response = client()
        .get(gateway.url(&format!("/v1/audio/voices?model={model}")))
        .bearer_auth(KEY)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200, "{model}");
    response.json().await.unwrap()
}
