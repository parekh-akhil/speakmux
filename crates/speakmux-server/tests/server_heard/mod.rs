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

/// The variables of the keys of an entry, in order: as many are written as
/// [`Heard::with_keys`] asks for.
const VARIABLES: [&str; 3] = ["ZQ_ENTRY_KEY", "ZQ_ENTRY_KEY_2", "ZQ_ENTRY_KEY_3"];

/// The voices of each model, by its id.
type ByModel = &'static [(&'static str, &'static [&'static str])];

/// Devanagari and Gujarati text, and text of Latin letters.
pub const HINDI: &str = "नमस्ते दुनिया";
pub const GUJARATI: &str = "નમસ્તે દુનિયા";
pub const ENGLISH: &str = "Hello there.";

/// An entry of the gateway with one model, `m`, on both sides, and the
/// speech models of [`Heard::offers_by_model`]. It keeps what it is sent,
/// has no place for a language in speech, and lists the `languages` of its
/// models and the `voices` it is given.
#[derive(Clone, Default)]
pub struct Heard {
    languages: &'static [&'static str],
    voices: &'static [&'static str],
    by_model: ByModel,
    keys: usize,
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

    /// One with a speech model for each item of `by_model`, beside `m`, that
    /// lists the voices given with it. A model it does not name lists none.
    pub fn offers_by_model(by_model: ByModel) -> Self {
        Self {
            by_model,
            ..Self::default()
        }
    }

    /// This one with `keys` credentials, 1 to 3, each played by it.
    pub fn with_keys(self, keys: usize) -> Self {
        Self { keys, ..self }
    }

    /// The speech models of the entry: `m`, then those of `by_model`.
    fn speech_models(&self) -> Vec<&'static str> {
        let more = self.by_model.iter().map(|(model, _)| *model);
        std::iter::once("m").chain(more).collect()
    }

    /// The variables of the keys of the entry.
    fn variables(&self) -> &'static [&'static str] {
        &VARIABLES[..self.keys.clamp(1, VARIABLES.len())]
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
            provider_requests: Vec::new(),
            audio: b"audio".to_vec().into(),
            format: request.format,
            ignored: request
                .language
                .iter()
                .map(|_| TtsField::Language)
                .collect(),
            tokens: None,
        };
        self.speech.lock().unwrap().push(request);
        self.answer(speech)
    }

    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        let voice = |id: &&str| Voice {
            id: (*id).to_owned(),
            name: (*id).to_owned(),
            languages: Vec::new(),
        };
        let listed = self.by_model.iter().find(|(id, _)| *id == model);
        let voices = listed.map_or(self.voices, |(_, voices)| *voices);
        Ok(voices.iter().map(voice).collect())
    }
}

#[async_trait]
impl SttProvider for Heard {
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        self.clips.lock().unwrap().push(request);
        self.answer(Transcript {
            provider_requests: Vec::new(),
            text: "heard".to_owned(),
            language: None,
            duration_seconds: None,
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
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
        .map(|(name, heard)| {
            let credentials: Vec<String> = heard
                .variables()
                .iter()
                .map(|variable| format!("env:{variable}"))
                .collect();
            let models = heard.speech_models();
            format!(
                "[providers.{name}]\nkind = \"openai_compatible\"\n\
                 base_url = \"http://127.0.0.1:9/v1\"\ncredentials = {credentials:?}\n\
                 stt_models = [\"m\"]\ntts_models = {models:?}\n\n"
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
    let keys = VARIABLES.map(|variable| (variable, "zq-entry-key"));
    let state = check(file, &env(&keys))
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
    let model = |id: &str, kind| ModelInfo {
        id: id.to_owned(),
        kind,
        limits: Limits {
            languages: heard.languages.iter().map(|&code| code.into()).collect(),
            ..Limits::default()
        },
    };
    let keys = vec![provider; heard.variables().len()];
    let with_stt = providers
        .with(name, Strategy::Ordered, keys)
        .with_model(name, model("m", ChainKind::Stt));
    heard
        .speech_models()
        .into_iter()
        .fold(with_stt, |providers, id| {
            providers.with_model(name, model(id, ChainKind::Tts))
        })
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
