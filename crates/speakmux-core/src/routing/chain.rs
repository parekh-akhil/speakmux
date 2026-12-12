//! A chain ready to run: its steps, the targets of each step with the
//! providers that serve them, and the four routing parts built from the
//! chain's switches.
//!
//! This module builds a [`Chain`]; the [`engine`](super::engine) runs a
//! request through one.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::fallback::FallbackRule;
use super::health::{HealthTracker, State};
use super::retry::RetryPolicy;
use super::select::Selector;
use super::target::{TargetId, expand};
use crate::config::{
    ChainConfig, ChainKind, Effective, LatencyConfig, MAX_MILLIS, StepConfig, Strategy, TargetRef,
};
use crate::speech::{SttProvider, TtsProvider};

/// The longest deadline the configuration allows. A longer one in a
/// configuration value that was not loaded from a file is held to it, so
/// that adding a deadline to the time of the clock cannot overflow.
const LONGEST_DEADLINE: Duration = Duration::from_millis(MAX_MILLIS);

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
/// The provider registry makes one from a configuration; a test makes one
/// from fake providers. Its `Debug` output shows entry names, strategies and
/// which sides each provider has, and no credential.
#[derive(Debug, Clone, Default)]
pub struct Providers {
    entries: BTreeMap<String, Entry>,
}

/// One provider entry of [`Providers`].
#[derive(Debug, Clone)]
struct Entry {
    strategy: Strategy,
    credentials: Vec<Provider>,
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
}

/// Why a chain could not be built.
///
/// The messages repeat the name of the chain, the name of a provider entry
/// and a model. All three come from the configuration, which
/// [`load`](crate::config::load) has checked to be ordinary names and a
/// model without hidden characters. No message holds a credential.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChainBuildError {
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
pub struct Chain {
    name: String,
    pub(super) deadline: Duration,
    pub(super) steps: Steps,
    pub(super) retry: RetryPolicy,
    pub(super) fallback: FallbackRule,
    pub(super) health: HealthTracker,
}

impl Chain {
    /// Builds the chain named `name` from its table `config`, the routing
    /// sections `effective` that apply to it
    /// ([`Config::effective`](crate::config::Config::effective)) and the
    /// built `providers`.
    ///
    /// A deadline above the longest one a configuration file may hold is
    /// held to that. The time of a step is what
    /// [`StepConfig::deadline_or`] gives, and a written target stands for
    /// the targets [`expand`] gives: the same two rules a report on the
    /// configuration uses.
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
    ) -> Result<Self, ChainBuildError> {
        let deadline = config.deadline().min(LONGEST_DEADLINE);
        let build = Build {
            chain: name,
            config,
            latency: &effective.latency,
            providers,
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
        })
    }

    /// The name of the chain in the configuration.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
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

    /// Whether the chain would call `target` at `now` or skip it because it
    /// is cooling down. Always [`State::Available`] when `[health]` is off
    /// for the chain, and for a target the chain does not have.
    #[must_use]
    pub fn state(&self, target: &TargetId, now: Instant) -> State {
        self.health.state(target, now)
    }
}

impl fmt::Debug for Chain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Chain")
            .field("name", &self.name)
            .field("kind", &self.kind())
            .field("deadline", &self.deadline)
            .field("targets", &self.targets())
            .finish_non_exhaustive()
    }
}

/// What building the steps of one chain needs.
struct Build<'a> {
    chain: &'a str,
    config: &'a ChainConfig,
    latency: &'a LatencyConfig,
    providers: &'a Providers,
}

impl Build<'_> {
    /// The steps of the chain. `side` takes from a built provider the side
    /// the chain's kind needs.
    fn steps<P>(
        &self,
        steps: &[StepConfig],
        side: impl Fn(&Provider) -> Option<P>,
    ) -> Result<Vec<Step<P>>, ChainBuildError> {
        if steps.is_empty() || steps.iter().any(|step| step.targets.is_empty()) {
            return Err(ChainBuildError::NoTargets {
                chain: self.chain.to_owned(),
            });
        }
        steps.iter().map(|step| self.step(step, &side)).collect()
    }

    fn step<P>(
        &self,
        step: &StepConfig,
        side: &impl Fn(&Provider) -> Option<P>,
    ) -> Result<Step<P>, ChainBuildError> {
        let written = step
            .targets
            .iter()
            .map(|target| self.written(target, side))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Step {
            // The rule for the time of a step is the configuration's.
            deadline: step.deadline_or(self.config).min(LONGEST_DEADLINE),
            selector: Selector::new(step.strategy, self.latency),
            keys: step
                .targets
                .iter()
                .map(|target| TargetId::of(target, 0))
                .collect(),
            written,
        })
    }

    /// The targets one written target stands for.
    fn written<P>(
        &self,
        target: &TargetRef,
        side: &impl Fn(&Provider) -> Option<P>,
    ) -> Result<Written<P>, ChainBuildError> {
        let entry = self
            .providers
            .entries
            .get(&target.provider)
            .filter(|entry| !entry.credentials.is_empty())
            .ok_or_else(|| ChainBuildError::NoProvider {
                chain: self.chain.to_owned(),
                provider: target.provider.clone(),
            })?;
        let providers = entry
            .credentials
            .iter()
            .enumerate()
            .map(|(credential, built)| {
                side(built).ok_or_else(|| ChainBuildError::WrongKind {
                    chain: self.chain.to_owned(),
                    target: TargetId::of(target, credential),
                    kind: self.config.kind,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Written {
            selector: Selector::new(entry.strategy, self.latency),
            ids: expand(target, providers.len()),
            providers,
        })
    }
}
