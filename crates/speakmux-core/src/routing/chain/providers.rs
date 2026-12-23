//! The built providers a chain is made from, with what is known of their
//! models: the limits of each and the voices of each that speaks.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use tokio::task::JoinSet;

use super::ModelInfo;
use crate::config::{ChainKind, Config, Strategy};
use crate::routing::limits::Limits;
use crate::speech::{SttProvider, TtsProvider, Voice};

/// One built provider: the adapter of one provider entry, sending one of the
/// entry's credentials. A side the adapter does not serve is `None`.
///
/// Cloning it is cheap: both sides are shared. Its `Debug` output says only
/// which sides it has, because an adapter holds a credential.
#[derive(Clone)]
pub struct Provider {
    /// Speech to text, when the adapter serves it.
    pub stt: Option<Arc<dyn SttProvider>>,
    /// Text to speech, when the adapter serves it.
    pub tts: Option<Arc<dyn TtsProvider>>,
}

impl fmt::Debug for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Provider")
            .field("stt", &self.stt.is_some())
            .field("tts", &self.tts.is_some())
            .finish()
    }
}

/// The built providers of a configuration, as a chain needs them: for each
/// provider entry its `strategy` and one [`Provider`] per credential, in the
/// order the entry lists its credentials.
///
/// It also holds what is known of the models of each entry, which a chain
/// checks a request against before it calls a target
/// ([`limits`](crate::routing::limits)):
///
/// - the limits of a model on one side ([`with_model`](Self::with_model)).
///   A target whose model and side have none given here has no limits. The
///   provider registry gives every model its kind's manifest lists;
/// - the voices a speaking model offers ([`with_voices`](Self::with_voices),
///   [`load_voices`](Self::load_voices)). A target whose model has no list
///   here, or an empty one, has its voice not checked.
///
/// The provider registry makes one from a configuration; a test makes one
/// from fake providers. Its `Debug` output shows entry names, strategies,
/// which sides each provider has and the known models, and no credential.
#[derive(Debug, Clone, Default)]
pub struct Providers {
    pub(super) entries: BTreeMap<String, Entry>,
    /// The models whose limits are known, by entry.
    models: BTreeMap<String, Vec<ModelInfo>>,
    /// The voices of a speaking model, by entry and model.
    voices: BTreeMap<(String, String), Vec<Voice>>,
}

/// One provider entry of [`Providers`].
#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub(super) strategy: Strategy,
    pub(super) credentials: Vec<Provider>,
}

impl Providers {
    /// No provider entry at all.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// These providers with the entry named `entry` added, or replaced when
    /// there is one of that name. `strategy` is the order among the entry's
    /// credentials, and `credentials` holds the provider built for each
    /// credential, at the place of that credential in the entry's list.
    #[must_use]
    pub fn with(mut self, entry: &str, strategy: Strategy, credentials: Vec<Provider>) -> Self {
        let built = Entry {
            strategy,
            credentials,
        };
        self.entries.insert(entry.to_owned(), built);
        self
    }

    /// The provider built for the credential at place `credential` of the
    /// entry named `entry`; `None` when there is none.
    #[must_use]
    pub fn provider(&self, entry: &str, credential: usize) -> Option<&Provider> {
        self.entries.get(entry)?.credentials.get(credential)
    }

    /// These providers with the limits of `model` known for the entry named
    /// `entry`, on the side `model.kind`. It replaces what was known of the
    /// same model on the same side. The entry need not be added yet.
    #[must_use]
    pub fn with_model(mut self, entry: &str, model: ModelInfo) -> Self {
        let known = self.models.entry(entry.to_owned()).or_default();
        let same = |held: &ModelInfo| held.id == model.id && held.kind == model.kind;
        match known.iter_mut().find(|held| same(held)) {
            Some(held) => *held = model,
            None => known.push(model),
        }
        self
    }

    /// These providers with `voices` as the voices `model` of the entry
    /// named `entry` offers, replacing any list known before. An empty list
    /// means the voice is not checked.
    #[must_use]
    pub fn with_voices(mut self, entry: &str, model: &str, voices: Vec<Voice>) -> Self {
        self.voices
            .insert((entry.to_owned(), model.to_owned()), voices);
        self
    }

    /// These providers with the voices of every speaking target asked for
    /// once: each target of a text-to-speech chain of `config`, and each
    /// text-to-speech model of `models` (the models each entry serves
    /// directly, by entry name).
    ///
    /// A target's list is asked of the provider of the entry's first
    /// credential: every credential of an entry is served by the same
    /// adapter, so the list does not depend on the key. A target whose entry
    /// has no provider here, or whose provider has no text-to-speech side,
    /// is left out. The lookups run at the same time, and each may take as
    /// long as a request that names a model directly (`direct_deadline_ms`
    /// of `[server]`), so all of them together take about that long at most,
    /// however many targets there are. A lookup that fails or takes longer
    /// leaves the target without a list, so its voice is not checked: the
    /// provider itself is then the judge of the voice, as it is for a
    /// provider that lists no voices.
    ///
    /// The lookups are tokio tasks and the time is read from the tokio
    /// clock, so the call must run inside a tokio runtime with time enabled.
    pub async fn load_voices(
        mut self,
        config: &Config,
        models: &BTreeMap<String, Vec<ModelInfo>>,
    ) -> Self {
        let bound = config.server.direct_deadline();
        let mut lookups = JoinSet::new();
        for (entry, model) in speaking(config, models) {
            let Some(provider) = self.first_tts(&entry) else {
                continue;
            };
            lookups.spawn(async move {
                let found = tokio::time::timeout(bound, provider.voices(&model)).await;
                ((entry, model), found)
            });
        }
        while let Some(done) = lookups.join_next().await {
            if let Ok((target, Ok(Ok(voices)))) = done {
                self.voices.insert(target, voices);
            }
        }
        self
    }

    /// The limits of `model` of the entry named `entry` on the side `kind`;
    /// no limits when none are known.
    pub(super) fn limits(&self, entry: &str, model: &str, kind: ChainKind) -> Limits {
        self.models
            .get(entry)
            .and_then(|known| {
                known
                    .iter()
                    .find(|held| held.id == model && held.kind == kind)
            })
            .map(|held| held.limits.clone())
            .unwrap_or_default()
    }

    /// The voices `model` of the entry named `entry` offers; empty when
    /// none are known.
    pub(super) fn voices(&self, entry: &str, model: &str) -> Vec<Voice> {
        self.voices
            .get(&(entry.to_owned(), model.to_owned()))
            .cloned()
            .unwrap_or_default()
    }

    /// The text-to-speech side of the first credential of `entry`.
    fn first_tts(&self, entry: &str) -> Option<Arc<dyn TtsProvider>> {
        self.entries.get(entry)?.credentials.first()?.tts.clone()
    }
}

/// Every speaking target of `config`'s chains and of `models`, each once, as
/// its entry and model.
fn speaking(
    config: &Config,
    models: &BTreeMap<String, Vec<ModelInfo>>,
) -> BTreeSet<(String, String)> {
    let chained = config
        .chains
        .values()
        .filter(|chain| chain.kind == ChainKind::Tts)
        .flat_map(|chain| chain.steps.iter())
        .flat_map(|step| step.targets.iter())
        .map(|target| (target.provider.clone(), target.model.clone()));
    let direct = models.iter().flat_map(|(entry, listed)| {
        listed
            .iter()
            .filter(|model| model.kind == ChainKind::Tts)
            .map(|model| (entry.clone(), model.id.clone()))
    });
    chained.chain(direct).collect()
}
