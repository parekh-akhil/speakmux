//! A chain ready to run: its steps, the targets of each step with the
//! providers that serve them and the limits and voices of their models, and
//! the four routing parts built from the chain's switches.
//!
//! This module builds a [`Chain`], from a chain of the configuration
//! ([`build_all`]) or for a model a provider entry serves directly
//! ([`build_direct`]); the [`engine`](super::engine) runs a request through
//! one.

mod build;
mod direct;
mod providers;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use self::build::Build;
pub use self::direct::{Direct, ModelInfo, build_direct};
pub use self::providers::{Provider, Providers};
use super::fallback::FallbackRule;
use super::health::{Cause, HealthTracker, State};
use super::limits::Limits;
use super::retry::RetryPolicy;
use super::select::Selector;
use super::target::TargetId;
use crate::config::{
    ChainConfig, ChainKind, ChunkingConfig, Config, Effective, LanguageConfig, MAX_MILLIS,
};
use crate::speech::{SttProvider, TtsProvider, Voice};

/// The longest deadline a configuration file may hold. A longer one, built
/// in code, is held to it, so that adding it to the clock cannot overflow.
const LONGEST_DEADLINE: Duration = Duration::from_millis(MAX_MILLIS);

/// Why a chain could not be built.
///
/// The messages repeat the name of the chain, of a provider entry and a
/// model, all from the configuration, which [`load`](crate::config::load)
/// has checked to hold no hidden character. No message holds a credential.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChainBuildError {
    /// The configuration has no chain of that name.
    #[error("the configuration has no chain named `{chain}`")]
    UnknownChain {
        /// The name that was asked for.
        chain: String,
    },
    /// The chain has no step, or one of its steps has no target.
    #[error(
        "chain `{chain}` has nothing to call: a chain needs at least one step and every step at \
         least one target"
    )]
    NoTargets {
        /// The name of the chain.
        chain: String,
    },
    /// A step names a provider entry for which no provider was built: the
    /// entry is unknown, or it has no credential.
    #[error("chain `{chain}`: no provider was built for the entry `{provider}`")]
    NoProvider {
        /// The name of the chain.
        chain: String,
        /// The name of the provider entry.
        provider: String,
    },
    /// A target cannot do what the chain is for: a speech-to-text chain
    /// names a provider without a speech-to-text side, or the same for text
    /// to speech.
    #[error("chain `{chain}` is of kind `{kind}` and its target `{target}` has no `{kind}` side")]
    WrongKind {
        /// The name of the chain.
        chain: String,
        /// The target that lacks the side.
        target: TargetId,
        /// The kind of the chain.
        kind: ChainKind,
    },
}

/// One target as a step writes it, `provider/model`, with the targets it
/// stands for: one per credential of the provider entry.
pub(super) struct Written<P> {
    /// The order among the credentials: the provider entry's strategy.
    pub(super) selector: Selector,
    /// The target of each credential, in the order of the entry's list.
    pub(super) ids: Vec<TargetId>,
    /// The provider of each credential, at the same places as `ids`.
    pub(super) providers: Vec<P>,
    /// What the model accepts, on the side of the chain.
    pub(super) limits: Limits,
    /// The voices the model offers; empty when they are not checked, and
    /// always for a speech-to-text chain.
    pub(super) voices: Vec<Voice>,
}

/// One step of a chain.
pub(super) struct Step<P> {
    /// The time the step may take, never more than the chain's deadline.
    pub(super) deadline: Duration,
    /// The order among the written targets: the step's strategy.
    pub(super) selector: Selector,
    /// One name for each written target, for the step's selector: the
    /// written target with its first credential.
    pub(super) keys: Vec<TargetId>,
    /// The written targets, at the same places as `keys`.
    pub(super) written: Vec<Written<P>>,
}

/// The steps of a chain, with providers of the side the chain serves.
pub(super) enum Steps {
    /// The steps of a speech-to-text chain.
    Stt(Vec<Step<Arc<dyn SttProvider>>>),
    /// The steps of a text-to-speech chain.
    Tts(Vec<Step<Arc<dyn TtsProvider>>>),
}

/// One chain of the configuration, ready to route requests.
///
/// A chain is `Send` and `Sync` and is used through `&self` by any number of
/// requests at once. It keeps what the routing parts remember between
/// requests: the health of its targets, the place of each round robin and
/// the measured latencies.
///
/// # How a step's targets expand
///
/// A step writes targets as `provider/model`. Each written target stands for
/// one target per credential of that provider entry. Two strategies order
/// them:
///
/// - the step's `strategy` orders the written targets, each as one unit;
/// - within a written target, the provider entry's `strategy` orders its
///   credentials.
///
/// A failure therefore moves on to the next credential of the same provider
/// before the next written target. For a step
/// `targets = ["groq/a", "deepgram/b"]` with `strategy = "latency"`, where
/// `groq` holds two credentials with `strategy = "round_robin"` and
/// `deepgram` one, a request tries, when `groq/a` is the faster of the two:
/// `groq/a`, `groq/a#2`, `deepgram/b`, and the next request
/// `groq/a#2`, `groq/a`, `deepgram/b`. When `deepgram/b` is faster it comes
/// first and the two `groq` targets follow, still next to each other.
///
/// For the step's `latency` strategy the time of a written target is the
/// average over the calls of all its credentials (see
/// [`Selector`]). Each written target of each step has a round robin and
/// latencies of its own for its credentials: the same provider entry
/// written in two steps, or with two models, is not spread as one.
///
/// A request orders the credentials of a written target when it gets to
/// that written target, and not before. So a round robin among the keys of
/// a provider moves only for a request that reaches the provider, and
/// `round_robin` among the written targets of a step together with
/// `round_robin` among the keys of each spreads the first calls evenly over
/// every pair of target and key.
///
/// # Health
///
/// One tracker keeps the health of the whole chain. A rejected or
/// rate-limited key is set aside for every model and every step of the
/// chain that uses it; failures in a row set aside one target (a key with
/// one model), wherever the chain writes it. Two chains do not share a
/// tracker: a key that one chain has set aside is still tried by another
/// chain that uses it, until it fails there too. This is a known limit.
///
/// # Limits
///
/// Each written target carries the limits of its model on the chain's side
/// and, in a text-to-speech chain, the voices the model offers, both as
/// [`Providers`] knows them when the chain is built. A request is checked
/// against them before each target is called
/// ([`limits`](super::limits)). Whether text over a target's `max_chars` may
/// be spoken in pieces, and in how many at most, is for the settings of
/// `[chunking]`, which the chain holds too. So is whether a target whose
/// model lists its `languages` is refused a request in a language that is not
/// among them: the `enforce` of `[language]`.
pub struct Chain {
    name: String,
    pub(super) deadline: Duration,
    pub(super) steps: Steps,
    pub(super) retry: RetryPolicy,
    pub(super) fallback: FallbackRule,
    pub(super) health: HealthTracker,
    /// The settings of `[chunking]`.
    pub(super) chunking: ChunkingConfig,
    /// The settings of `[language]`.
    pub(super) language: LanguageConfig,
}

impl Chain {
    /// Builds the chain named `name` of `config` over the built
    /// `providers`: the chain's table together with the routing sections
    /// that apply to it ([`Config::effective`]), and the settings of
    /// `[chunking]` and `[language]`. This is the way to build a chain of a
    /// configuration; [`new`](Self::new) takes the parts apart.
    ///
    /// # Errors
    ///
    /// Returns [`ChainBuildError::UnknownChain`] when `config` has no chain
    /// named `name`, and otherwise what [`new`](Self::new) returns.
    pub fn from_config(
        config: &Config,
        name: &str,
        providers: &Providers,
    ) -> Result<Self, ChainBuildError> {
        let unknown = || ChainBuildError::UnknownChain {
            chain: name.to_owned(),
        };
        let table = config.chains.get(name).ok_or_else(unknown)?;
        let effective = config.effective(name).ok_or_else(unknown)?;
        Self::new(
            name,
            table,
            &effective,
            providers,
            config.chunking,
            config.language.clone(),
        )
    }

    /// Builds the chain named `name` from its table `config`, the routing
    /// sections `effective` that apply to it, the built `providers` and the
    /// settings of `[chunking]`, `chunking`: whether text over a target's
    /// `max_chars` may be spoken in pieces, and in how many at most, or is
    /// refused for that target, and the settings of `[language]`, `language`:
    /// whether a target whose model lists its languages is refused a request
    /// in another one. A caller that has a whole configuration uses
    /// [`from_config`](Self::from_config), which cannot pair a table with
    /// the sections of another chain.
    ///
    /// A deadline above the longest one a configuration file may hold is
    /// held to that. The time of a step is what
    /// [`StepConfig::deadline_or`](crate::config::StepConfig::deadline_or)
    /// gives, and a written target stands for the targets
    /// [`expand`](super::target::expand) gives: the same two rules a report on the
    /// configuration uses. The limits and voices of each target are those
    /// `providers` knows.
    ///
    /// # Errors
    ///
    /// Returns [`ChainBuildError::NoTargets`] when the chain has no step or
    /// a step has no target, [`ChainBuildError::NoProvider`] when a step
    /// names a provider entry that `providers` does not hold or holds
    /// without a credential, and [`ChainBuildError::WrongKind`] when the
    /// provider of a target lacks the side the chain's kind needs.
    pub fn new(
        name: &str,
        config: &ChainConfig,
        effective: &Effective,
        providers: &Providers,
        chunking: ChunkingConfig,
        language: LanguageConfig,
    ) -> Result<Self, ChainBuildError> {
        let deadline = config.deadline().min(LONGEST_DEADLINE);
        let build = Build {
            chain: name,
            config,
            latency: &effective.latency,
            providers,
            longest: LONGEST_DEADLINE,
        };
        let steps = match config.kind {
            ChainKind::Stt => Steps::Stt(build.steps(&config.steps, |built| built.stt.clone())?),
            ChainKind::Tts => Steps::Tts(build.steps(&config.steps, |built| built.tts.clone())?),
        };
        Ok(Self {
            name: name.to_owned(),
            deadline,
            steps,
            retry: RetryPolicy::new(&effective.retry),
            fallback: FallbackRule::new(&effective.fallback),
            health: HealthTracker::new(&effective.health),
            chunking,
            language,
        })
    }

    /// The name of the chain in the configuration.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The time one request may take over all steps.
    #[must_use]
    pub fn deadline(&self) -> Duration {
        self.deadline
    }

    /// Whether the chain serves speech to text or text to speech.
    #[must_use]
    pub fn kind(&self) -> ChainKind {
        match self.steps {
            Steps::Stt(_) => ChainKind::Stt,
            Steps::Tts(_) => ChainKind::Tts,
        }
    }

    /// The targets of each step, in the order the configuration gives them:
    /// the written targets in written order, each followed by its further
    /// credentials. It is the order of the `ordered` strategy.
    #[must_use]
    pub fn targets(&self) -> Vec<Vec<TargetId>> {
        fn of<P>(steps: &[Step<P>]) -> Vec<Vec<TargetId>> {
            let ids = |step: &Step<P>| {
                step.written
                    .iter()
                    .flat_map(|written| written.ids.iter().cloned())
                    .collect()
            };
            steps.iter().map(ids).collect()
        }
        match &self.steps {
            Steps::Stt(steps) => of(steps),
            Steps::Tts(steps) => of(steps),
        }
    }

    /// The voices of each written target of a text-to-speech chain, in the
    /// order of the configuration, each target once, under its first
    /// credential: the lists a request's voice is checked against. A list is
    /// empty when none is known, and then the voice is not checked. A
    /// speech-to-text chain gives nothing.
    #[must_use]
    pub fn voices(&self) -> Vec<(&TargetId, &[Voice])> {
        let Steps::Tts(steps) = &self.steps else {
            return Vec::new();
        };
        let mut seen = BTreeSet::new();
        steps
            .iter()
            .flat_map(|step| step.keys.iter().zip(&step.written))
            .filter(|(key, _)| seen.insert((&key.provider, &key.model)))
            .map(|(key, written)| (key, written.voices.as_slice()))
            .collect()
    }

    /// Whether the chain would call `target` at `now` or skip it because it
    /// is cooling down. Always [`State::Available`] when `[health]` is off
    /// for the chain, and for a target whose key the chain does not have.
    #[must_use]
    pub fn state(&self, target: &TargetId, now: Instant) -> State {
        self.health.state(target, now)
    }

    /// When the soonest quota cooldown among the chain's targets ends, as
    /// seen at `now`: the earliest `until` of a target that is
    /// [`State::CoolingDown`] with [`Cause::Quota`], when one target is
    /// cooling down for quota and will be called again at that time. `None`
    /// when no target is, and always when `[health]` is off. Nothing is
    /// changed by asking.
    #[must_use]
    pub fn quota_cooldown_end(&self, now: Instant) -> Option<Instant> {
        self.targets()
            .iter()
            .flatten()
            .filter_map(|target| match self.health.state(target, now) {
                State::CoolingDown {
                    until,
                    cause: Cause::Quota,
                } => Some(until),
                State::CoolingDown { .. } | State::Available => None,
            })
            .min()
    }
}

impl fmt::Debug for Chain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Chain")
            .field("name", &self.name)
            .field("kind", &self.kind())
            .field("deadline", &self.deadline)
            .field("targets", &self.targets())
            .field("chunking", &self.chunking)
            .field("language", &self.language)
            .finish_non_exhaustive()
    }
}

/// Builds every chain of `config` over the built `providers`, each under
/// its name ([`Chain::from_config`]). A configuration without a chain gives
/// an empty map.
///
/// # Errors
///
/// Returns the error of every chain that cannot be built, in the order of
/// the chain names, and no chain at all: see [`Chain::new`] for what stops
/// a chain from being built.
pub fn build_all(
    config: &Config,
    providers: &Providers,
) -> Result<BTreeMap<String, Chain>, Vec<ChainBuildError>> {
    let mut chains = BTreeMap::new();
    let mut errors = Vec::new();
    for name in config.chains.keys() {
        match Chain::from_config(config, name, providers) {
            Ok(chain) => {
                chains.insert(name.clone(), chain);
            }
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        Ok(chains)
    } else {
        Err(errors)
    }
}
