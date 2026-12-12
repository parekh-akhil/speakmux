//! The configuration as the rest of the gateway reads it.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use url::Url;

use super::{
    FallbackConfig, FallbackOverride, HealthConfig, HealthOverride, LatencyConfig, LatencyOverride,
    RetryConfig, RetryOverride, SecretRef,
};

/// A loaded configuration file. Build one with [`load`](super::load), which
/// checks everything this type promises.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// The provider entries, by name.
    pub providers: BTreeMap<String, ProviderEntry>,
    /// The chains, by name.
    pub chains: BTreeMap<String, ChainConfig>,
    /// `[retry]` for the whole gateway.
    pub retry: RetryConfig,
    /// `[fallback]` for the whole gateway.
    pub fallback: FallbackConfig,
    /// `[health]` for the whole gateway.
    pub health: HealthConfig,
    /// `[latency]` for the whole gateway.
    pub latency: LatencyConfig,
}

impl Config {
    /// The routing sections as they apply to the chain named `chain`: each
    /// field from the chain's own table where the chain sets it, and from the
    /// gateway's section otherwise. `None` when there is no such chain.
    #[must_use]
    pub fn effective(&self, chain: &str) -> Option<Effective> {
        let chain = self.chains.get(chain)?;
        Some(Effective {
            retry: self.retry.with(&chain.retry),
            fallback: self.fallback.with(&chain.fallback),
            health: self.health.with(&chain.health),
            latency: self.latency.with(&chain.latency),
        })
    }
}

/// The routing sections that apply to one chain. See [`Config::effective`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effective {
    /// The retry switches of the chain.
    pub retry: RetryConfig,
    /// The fallback switches of the chain.
    pub fallback: FallbackConfig,
    /// The health switches of the chain.
    pub health: HealthConfig,
    /// The numbers of the `latency` strategy for the chain.
    pub latency: LatencyConfig,
}

/// One `[providers.<name>]` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderEntry {
    /// Which adapter serves the entry. It is the entry's name unless the file
    /// sets `kind`. Loading does not check it against the adapters that
    /// exist; the provider registry does.
    pub kind: String,
    /// The base URL of the provider's API, for an adapter that needs one. An
    /// absolute `http` or `https` URL.
    pub base_url: Option<Url>,
    /// The credentials, at least one. Each is one target.
    pub credentials: Vec<SecretRef>,
    /// The order in which the credentials are tried.
    pub strategy: Strategy,
}

/// One `[chains.<name>]` table.
#[derive(Debug, Clone, PartialEq)]
pub struct ChainConfig {
    /// Whether the chain serves speech to text or text to speech.
    pub kind: ChainKind,
    /// The time one request may take over all steps, in milliseconds, 1 or
    /// more.
    pub deadline_ms: u64,
    /// The steps in the order they run, at least one.
    pub steps: Vec<StepConfig>,
    /// What `[chains.<name>.retry]` sets.
    pub retry: RetryOverride,
    /// What `[chains.<name>.fallback]` sets.
    pub fallback: FallbackOverride,
    /// What `[chains.<name>.health]` sets.
    pub health: HealthOverride,
    /// What `[chains.<name>.latency]` sets.
    pub latency: LatencyOverride,
}

impl ChainConfig {
    /// [`deadline_ms`](Self::deadline_ms) as a [`Duration`].
    #[must_use]
    pub fn deadline(&self) -> Duration {
        Duration::from_millis(self.deadline_ms)
    }
}

/// One `[[chains.<name>.steps]]` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepConfig {
    /// The targets that can do the step's job, at least one. Each names a
    /// configured provider.
    pub targets: Vec<TargetRef>,
    /// The order in which the targets are tried.
    pub strategy: Strategy,
    /// The time the step may take, in milliseconds, 1 or more and not above
    /// the chain's deadline. `None` leaves the step the chain's deadline.
    pub deadline_ms: Option<u64>,
}

impl StepConfig {
    /// [`deadline_ms`](Self::deadline_ms) as a [`Duration`].
    #[must_use]
    pub fn deadline(&self) -> Option<Duration> {
        self.deadline_ms.map(Duration::from_millis)
    }
}

/// A target as a step writes it, `provider/model`. It stands for one target
/// per credential of that provider.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TargetRef {
    /// The name of a provider entry.
    pub provider: String,
    /// The model, as the provider names it. It may contain a `/`.
    pub model: String,
}

impl TargetRef {
    /// Reads `provider/model`, split at the first `/`. `None` when there is
    /// no `/` or a part is empty.
    pub(super) fn parse(text: &str) -> Option<Self> {
        let (provider, model) = text.split_once('/')?;
        (!provider.is_empty() && !model.is_empty()).then(|| Self {
            provider: provider.to_owned(),
            model: model.to_owned(),
        })
    }
}

impl fmt::Display for TargetRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.provider, self.model)
    }
}

/// How the targets of a step, or the credentials of a provider, are ordered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Strategy {
    /// As written in the configuration. The default.
    #[default]
    Ordered,
    /// Starting one place further on each request.
    RoundRobin,
    /// Fastest first, by a moving average of recent successful calls.
    Latency,
}

impl Strategy {
    /// Every strategy.
    pub const ALL: [Self; 3] = [Self::Ordered, Self::RoundRobin, Self::Latency];

    /// The strategy's name in the file.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Ordered => "ordered",
            Self::RoundRobin => "round_robin",
            Self::Latency => "latency",
        }
    }
}

impl fmt::Display for Strategy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What a chain does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChainKind {
    /// Speech to text.
    Stt,
    /// Text to speech.
    Tts,
}

impl ChainKind {
    /// Every kind.
    pub const ALL: [Self; 2] = [Self::Stt, Self::Tts];

    /// The kind's name in the file.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Stt => "stt",
            Self::Tts => "tts",
        }
    }
}

impl fmt::Display for ChainKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
