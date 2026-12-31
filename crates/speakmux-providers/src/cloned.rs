//! Voices made from a recording of someone, each known to requests by the
//! name its owner gave it.
//!
//! A provider that makes such a voice ([`TtsProvider::clone_voice`]) gives
//! back what it needs to speak with it again. The gateway keeps that under a
//! name, and [`speak_with`] puts it in the place of the name when a request
//! goes to the model for such voices. So a request, a route and a voice alias
//! hold the name only.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

use async_trait::async_trait;
use speakmux_core::config::Config;
use speakmux_core::routing::chain::{Provider, Providers};
use speakmux_core::speech::{
    AudioInput, BilledCost, Cloning, ErrorKind, KeyCheck, ProviderError, Refusal, Speech,
    SpeechStream, TtsProvider, TtsRequest, Voice,
};

/// The voices of one provider entry: what the provider wants back, by name.
type OfEntry = BTreeMap<String, Arc<str>>;

/// The voices made from a recording. Cloning it is cheap: the clones share
/// one value, so a voice that is added or taken out counts from the next
/// request on, without a reload.
#[derive(Clone, Default)]
pub struct ClonedVoices(Arc<RwLock<BTreeMap<String, OfEntry>>>);

impl ClonedVoices {
    /// Holds `voices` in place of what it held: for each its provider entry,
    /// its name and what the provider gave for it.
    pub fn replace(&self, voices: impl IntoIterator<Item = (String, String, String)>) {
        let mut held = BTreeMap::<String, OfEntry>::new();
        for (entry, name, print) in voices {
            held.entry(entry).or_default().insert(name, print.into());
        }
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = held;
    }

    /// The voices of the provider entry `entry`, sorted by name.
    #[must_use]
    pub fn of(&self, entry: &str) -> Vec<Voice> {
        let held = self.0.read().unwrap_or_else(PoisonError::into_inner);
        let names = held.get(entry).into_iter().flat_map(BTreeMap::keys);
        names
            .map(|name| Voice {
                id: name.clone(),
                name: name.clone(),
                languages: Vec::new(),
            })
            .collect()
    }

    /// What the provider gave for the voice `name` of `entry`.
    fn print(&self, entry: &str, name: &str) -> Option<Arc<str>> {
        let held = self.0.read().unwrap_or_else(PoisonError::into_inner);
        held.get(entry)?.get(name).cloned()
    }
}

impl fmt::Debug for ClonedVoices {
    /// Only how many there are.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let held = self.0.read().unwrap_or_else(PoisonError::into_inner);
        let count: usize = held.values().map(BTreeMap::len).sum();
        write!(f, "ClonedVoices({count})")
    }
}

/// How the provider entry `entry` of `providers` makes voices from a
/// recording; `None` when it cannot.
#[must_use]
pub fn cloning(providers: &Providers, entry: &str) -> Option<Cloning> {
    providers.provider(entry, 0)?.tts.as_ref()?.cloning()
}

/// `providers` with each entry of `config` that makes voices from a recording
/// speaking with those of `voices`, by their names.
#[must_use]
pub fn speak_with(providers: Providers, config: &Config, voices: &ClonedVoices) -> Providers {
    let entries = config.providers.iter();
    entries.fold(providers, |providers, (name, entry)| {
        let Some(cloning) = cloning(&providers, name) else {
            return providers;
        };
        let credentials: Vec<Provider> = (0..)
            .map_while(|place| providers.provider(name, place).cloned())
            .map(|provider| Provider {
                tts: provider.tts.map(|inner| {
                    Arc::new(ByName {
                        inner,
                        entry: name.clone(),
                        model: cloning.model,
                        voices: voices.clone(),
                    }) as Arc<dyn TtsProvider>
                }),
                ..provider
            })
            .collect();
        providers.with(name, entry.strategy, credentials)
    })
}

/// A provider whose model for voices made from a recording takes their names.
struct ByName {
    inner: Arc<dyn TtsProvider>,
    entry: String,
    /// The model for such voices.
    model: &'static str,
    voices: ClonedVoices,
}

impl ByName {
    /// `request` with what the provider knows its voice by.
    ///
    /// # Errors
    ///
    /// Refuses a voice that is not there, so that a chain moves on.
    fn known(&self, request: TtsRequest) -> Result<TtsRequest, ProviderError> {
        if request.model != self.model {
            return Ok(request);
        }
        let print = self.voices.print(&self.entry, &request.voice);
        let print = print.ok_or_else(|| {
            ProviderError::refused(ErrorKind::UnsupportedCapability, Refusal::UnknownVoice)
        })?;
        Ok(TtsRequest {
            voice: print.to_string(),
            ..request
        })
    }
}

#[async_trait]
impl TtsProvider for ByName {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        self.inner.synthesize(self.known(request)?).await
    }

    async fn stream(&self, request: TtsRequest) -> Result<SpeechStream, ProviderError> {
        self.inner.stream(self.known(request)?).await
    }

    /// The voices of a model. None for the model of voices made from a
    /// recording: a chain keeps the list it is given when it is built, and
    /// those come and go.
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        if model == self.model {
            return Ok(Vec::new());
        }
        self.inner.voices(model).await
    }

    async fn check_key(&self) -> Option<Result<KeyCheck, ProviderError>> {
        self.inner.check_key().await
    }

    async fn billed_cost(&self, request: &str) -> Option<Result<BilledCost, ProviderError>> {
        self.inner.billed_cost(request).await
    }

    fn cloning(&self) -> Option<Cloning> {
        self.inner.cloning()
    }

    async fn clone_voice(&self, sample: AudioInput) -> Result<String, ProviderError> {
        self.inner.clone_voice(sample).await
    }
}
