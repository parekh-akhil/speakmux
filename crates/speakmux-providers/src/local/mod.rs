//! The models on this computer: speech to text and text to speech with no
//! provider, no key and no network ([`speakmux_local`]).
//!
//! The registry knows the kind and its models, but cannot run one: that takes
//! the processes and the folder of the running gateway, which it hands over as
//! a [`Speech`] with [`run_with`]. Until then, and in a build without the
//! speech library, every request is refused.

#[cfg(test)]
mod live;
mod speech;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use speakmux_core::config::{Config, LocalConfig};
use speakmux_core::routing::chain::{Provider, Providers};
use speakmux_core::speech::{
    ErrorKind, ProviderError, Refusal, SttDetail, SttProvider, SttRequest, Transcript,
};
use speakmux_local::host::{Host, HostError, Wanted};
use speakmux_local::models::{Model, Side};
use speakmux_local::shelf::{Found, Shelf};
use speakmux_local::wire::Why;

/// The languages Whisper has a sign for, as it writes them. It knows some of
/// them badly: the manifest says which are any good. The library ends its
/// process over any other.
const WHISPER_LANGUAGES: &[&str] = &[
    "af", "am", "ar", "as", "az", "ba", "be", "bg", "bn", "bo", "br", "bs", "ca", "cs", "cy", "da",
    "de", "el", "en", "es", "et", "eu", "fa", "fi", "fo", "fr", "gl", "gu", "ha", "haw", "he",
    "hi", "hr", "ht", "hu", "hy", "id", "is", "it", "ja", "jw", "ka", "kk", "km", "kn", "ko", "la",
    "lb", "ln", "lo", "lt", "lv", "mg", "mi", "mk", "ml", "mn", "mr", "ms", "mt", "my", "ne", "nl",
    "nn", "no", "oc", "pa", "pl", "ps", "pt", "ro", "ru", "sa", "sd", "si", "sk", "sl", "sn", "so",
    "sq", "sr", "su", "sv", "sw", "ta", "te", "tg", "th", "tk", "tl", "tr", "tt", "uk", "ur", "uz",
    "vi", "yi", "yo", "zh",
];

/// What runs the models of a gateway: it outlives a reload of the settings, so
/// that a model stays loaded.
#[derive(Debug, Clone)]
pub struct Speech {
    /// The processes.
    pub host: Host,
    /// The models that may be there.
    pub models: &'static [Model],
    /// Where they are.
    pub shelf: Shelf,
}

/// `providers` with the entries of `config` that run on this computer served
/// by `speech`.
#[must_use]
pub fn run_with(providers: Providers, config: &Config, speech: &Speech) -> Providers {
    config
        .providers
        .iter()
        .filter(|(_, entry)| entry.is_local())
        .fold(providers, |providers, (name, entry)| {
            let local = Arc::new(Local::new(speech.clone(), &config.local));
            let provider = Provider {
                stt: Some(Arc::clone(&local) as Arc<dyn SttProvider>),
                tts: Some(local),
            };
            providers.with(name, entry.strategy, vec![provider])
        })
}

/// The models on this computer, as a provider.
#[derive(Debug, Clone, Default)]
pub struct Local(Option<Running>);

#[derive(Debug, Clone)]
struct Running {
    speech: Speech,
    threads: u16,
    keep: Duration,
}

impl Local {
    /// The models that `speech` runs, as `config` says.
    #[must_use]
    pub fn new(speech: Speech, config: &LocalConfig) -> Self {
        Self(Some(Running {
            speech,
            threads: config.threads_used(),
            keep: config.keep_loaded(),
        }))
    }

    /// What runs the models.
    ///
    /// # Errors
    ///
    /// A refusal in a build without the speech library.
    fn running(&self) -> Result<&Running, ProviderError> {
        let built_without = "this speakmux was built without speech on this computer";
        self.0.as_ref().ok_or_else(|| cannot(built_without))
    }
}

impl Running {
    /// The model `name`, which serves `side`.
    ///
    /// # Errors
    ///
    /// A refusal when speakmux has no such model.
    fn model(&self, name: &str, side: Side) -> Result<&'static Model, ProviderError> {
        let mut models = self.speech.models.iter();
        models
            .find(|model| model.name == name && model.side == side)
            .ok_or_else(|| cannot("speakmux has no such model for this computer"))
    }

    /// How to run `model`, which is on this computer.
    ///
    /// # Errors
    ///
    /// A refusal when it is not.
    async fn wanted(&self, model: &'static Model) -> Result<Wanted, ProviderError> {
        let shelf = self.speech.shelf.clone();
        // A look at the disk, which may be a slow one.
        let look = tokio::task::spawn_blocking(move || shelf.look(model));
        if !matches!(look.await, Ok(Found::Whole)) {
            return Err(ProviderError::refused(
                ErrorKind::Upstream,
                Refusal::ModelNotHere,
            ));
        }
        Ok(Wanted {
            model: model.name.to_owned(),
            folder: self.speech.shelf.place(model),
            threads: self.threads,
        })
    }
}

#[async_trait]
impl SttProvider for Local {
    /// Writes a recording down with a model on this computer.
    ///
    /// # Errors
    ///
    /// Refuses, before the model is started, a request for timings or with a
    /// prompt (`UnsupportedCapability`), one in a language Whisper has no sign
    /// for (`UnsupportedLanguage`), and one for a model that is not on this
    /// computer (`Upstream`). Any request is refused in a build without the
    /// speech library.
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        let running = self.running()?;
        if request.detail != SttDetail::Text {
            return Err(cannot(
                "a model on this computer returns text only, without segments or word timings",
            ));
        }
        if request.prompt.is_some() {
            return Err(cannot("a model on this computer takes no prompt"));
        }
        let model = running.model(&request.model, Side::Stt)?;
        let language = request.language.as_deref().map(bare);
        let known = |language: &str| WHISPER_LANGUAGES.contains(&language);
        if is_whisper(model) && !language.as_deref().is_none_or(known) {
            return Err(ProviderError::refused(
                ErrorKind::UnsupportedLanguage,
                Refusal::Other("Whisper does not know this language"),
            ));
        }
        let wanted = running.wanted(model).await?;
        let heard = running
            .speech
            .host
            .hear(
                &wanted,
                running.keep,
                language.as_deref(),
                request.audio.bytes,
            )
            .await
            .map_err(failed)?;
        Ok(Transcript {
            text: heard.text,
            language: heard.language,
            duration_seconds: Some(heard.seconds),
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
            provider_requests: Vec::new(),
        })
    }
}

/// Whether `model` is one of OpenAI's, which are told the language. Those of
/// Meta find it themselves.
fn is_whisper(model: &Model) -> bool {
    model.name.starts_with("whisper-")
}

/// The first part of the language code `code`, as a model takes it: `hi` for
/// `hi-IN`.
fn bare(code: &str) -> String {
    let first = code.split('-').next().unwrap_or(code);
    first.trim().to_ascii_lowercase()
}

/// A refusal of what no model here can do.
fn cannot(reason: &'static str) -> ProviderError {
    ProviderError::refused(ErrorKind::UnsupportedCapability, Refusal::Other(reason))
}

/// The error of a model that did not answer.
fn failed(error: HostError) -> ProviderError {
    let kind = match &error {
        HostError::Failed { why, .. } => match why {
            Why::Format => ErrorKind::UnsupportedFormat,
            Why::Recording => ErrorKind::InvalidRequest,
            Why::TooLong => ErrorKind::InputTooLarge,
            Why::Model => ErrorKind::Upstream,
        },
        HostError::NotStarted(_) | HostError::Ended => ErrorKind::Upstream,
    };
    ProviderError::new(kind, error.to_string())
}
