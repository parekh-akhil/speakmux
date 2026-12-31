//! The configuration as the rest of the gateway reads it.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use url::Url;

use super::names::is_model;
use super::{
    AdminConfig, ByLanguage, ChunkingConfig, FallbackConfig, FallbackOverride, HealthConfig,
    HealthOverride, LanguageConfig, LatencyConfig, LatencyOverride, LocalConfig, RetryConfig,
    RetryOverride, SecretRef, ServerConfig, StoreConfig, StreamingConfig, UsageConfig,
    VoicesConfig,
};
use super::{
    AgentConfig, BillingConfig, MetricsConfig, NetworkConfig, PricesConfig, ProxyChoice,
    ProxyConfig, TelemetryConfig,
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
    /// `[server]` and `[server.auth]`.
    pub server: ServerConfig,
    /// `[chunking]`.
    pub chunking: ChunkingConfig,
    /// `[streaming]`.
    pub streaming: StreamingConfig,
    /// `[admin]`.
    pub admin: AdminConfig,
    /// `[store]`.
    pub store: StoreConfig,
    /// `[usage]`.
    pub usage: UsageConfig,
    /// `[local]`.
    pub local: LocalConfig,
    /// `[voices]` and its aliases.
    pub voices: VoicesConfig,
    /// `[language]` and `[language.scripts]`.
    pub language: LanguageConfig,
    /// `[prices]`: the owner's prices of models.
    pub prices: PricesConfig,
    /// `[billing]`.
    pub billing: BillingConfig,
    /// The outbound proxies, by name.
    pub proxies: BTreeMap<String, ProxyConfig>,
    /// `[network]`.
    pub network: NetworkConfig,
    /// `[metrics]`.
    pub metrics: MetricsConfig,
    /// `[telemetry]`.
    pub telemetry: TelemetryConfig,
    /// The voice agents, by name.
    pub agents: BTreeMap<String, AgentConfig>,
}

impl Config {
    /// Where a key of `earlier`, a provider entry and the place of a
    /// credential in its list, is in this configuration: `None` when the
    /// entry is gone, its kind or base URL changed, it no longer lists that
    /// reference, or its calls leave through another proxy than before. What a reload uses to carry health over
    /// ([`Chain::carry_health_from`](crate::routing::chain::Chain::carry_health_from)).
    #[must_use]
    pub fn key_place(&self, earlier: &Self, entry: &str, place: usize) -> Option<usize> {
        let before = earlier.providers.get(entry)?;
        let now = self.providers.get(entry)?;
        if before.kind != now.kind || before.base_url != now.base_url {
            return None;
        }
        if now.is_local() {
            return Some(place);
        }
        let reference = before.credentials.get(place)?;
        if self.leaves_otherwise(earlier, entry, reference) {
            return None;
        }
        now.credentials.iter().position(|key| key == reference)
    }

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
    /// sets `kind`, and follows the same rule as a name (see
    /// [`is_entry_name`](super::is_entry_name)). Loading does not check it
    /// against the adapters that exist; the provider registry does.
    pub kind: String,
    /// The base URL of the provider's API, for an adapter that needs one. An
    /// absolute `http` or `https` URL with a host and without a user name, a
    /// password, a query or a fragment, so that it cannot carry a secret.
    pub base_url: Option<Url>,
    /// The credentials, at least one and none twice. Each is one target. None
    /// for a provider that runs on this computer
    /// ([`is_local`](Self::is_local)), which is one target.
    pub credentials: Vec<SecretRef>,
    /// The order in which the credentials are tried. `latency` among
    /// credentials uses the `[latency]` values of the chain being served,
    /// because a provider entry has no `[latency]` table of its own.
    pub strategy: Strategy,
    /// The speech-to-text models the entry may serve directly, as
    /// `stt_models` writes them, or `None` when the file does not write the
    /// list. Each follows the rule for the model of a target (see
    /// [`TargetRef::model`]), none twice. For a kind whose manifest lists
    /// its models, the list chooses among the manifest's speech-to-text
    /// models, and without it the entry serves all of them; for a kind that
    /// lists none (`openai_compatible`), the list says which models of the
    /// server transcribe, and without it none does. The provider registry
    /// applies the rule.
    pub stt_models: Option<Vec<String>>,
    /// The text-to-speech models the entry may serve directly, as
    /// `tts_models` writes them, with the same rule as
    /// [`stt_models`](Self::stt_models) for the other side.
    pub tts_models: Option<Vec<String>>,
    /// The name the web page shows for the entry in place of its name in
    /// the file, when the file writes one: 1 to
    /// [`MAX_DISPLAY_NAME_LENGTH`](super::MAX_DISPLAY_NAME_LENGTH)
    /// characters, any script, no control or invisible character.
    pub display_name: Option<String>,
    /// The proxy of every call to the provider, or `None` to go by
    /// `[network]`. [`Config::route_of`] applies the rule.
    pub proxy: Option<ProxyChoice>,
    /// For a key of [`credentials`](Self::credentials) that has a proxy of
    /// its own, that proxy, in place of [`proxy`](Self::proxy).
    pub key_proxies: BTreeMap<SecretRef, ProxyChoice>,
    /// What of the provider's own API an app may call through the gateway
    /// with this entry's keys. Default [`Passthrough::Off`].
    pub passthrough: Passthrough,
}

/// The `passthrough` of a provider entry: what of the provider's own API an
/// app may call at `/passthrough/<entry>/` (decision record 0017).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Passthrough {
    /// Nothing.
    #[default]
    Off,
    /// The speech endpoints and the list of models.
    Speech,
    /// Everything the entry's keys may do, the provider's account included.
    All,
}

impl Passthrough {
    /// Every value, in the order a message lists them.
    pub const ALL_VALUES: [Self; 3] = [Self::Off, Self::Speech, Self::All];

    /// The value as the file writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Speech => "speech",
            Self::All => "all",
        }
    }

    /// The value `text` writes.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        Self::ALL_VALUES
            .into_iter()
            .find(|value| value.name() == text)
    }
}

impl ProviderEntry {
    /// The list of models the entry writes for the side `kind`:
    /// [`stt_models`](Self::stt_models) or
    /// [`tts_models`](Self::tts_models).
    #[must_use]
    pub fn models(&self, kind: ChainKind) -> Option<&[String]> {
        match kind {
            ChainKind::Stt => self.stt_models.as_deref(),
            ChainKind::Tts => self.tts_models.as_deref(),
        }
    }
}

/// One `[chains.<name>]` table.
#[derive(Debug, Clone, PartialEq)]
pub struct ChainConfig {
    /// Whether the chain serves speech to text or text to speech.
    pub kind: ChainKind,
    /// The name the web page shows for the chain in place of its name in
    /// the file, with the rule of [`ProviderEntry::display_name`].
    pub display_name: Option<String>,
    /// The time one request may take over all steps, in milliseconds, from 1
    /// to 86400000 (24 hours).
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
    /// The voice used when a request names none: an alias or a provider's
    /// voice, following the rule for a voice (see
    /// [`Voices::default`](super::Voices::default)). Only a chain of
    /// [`ChainKind::Tts`] may set it. Default none.
    pub default_voice: Option<String>,
    /// The language used when the request names none and none is found in
    /// the text, as a code of the form of
    /// [`is_language_code`](super::is_language_code). Only a chain of
    /// [`ChainKind::Tts`] may set it. Default none.
    pub default_language: Option<String>,
    /// The chain that serves each language, by code, in the case it was
    /// written in. Each names another chain of the file of the same kind that
    /// has no `languages` of its own, so a request is moved by one hop at
    /// most. An empty table is the same as none. Default none.
    pub languages: ByLanguage<String>,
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
    /// The targets that can do the step's job, at least one and none twice.
    /// Each names a configured provider.
    pub targets: Vec<TargetRef>,
    /// The order in which the targets are tried.
    pub strategy: Strategy,
    /// The time the step may take, in milliseconds, from 1 to 86400000 (24
    /// hours) and not above the chain's deadline. `None` leaves the step the
    /// chain's deadline; see [`deadline_or`](Self::deadline_or).
    pub deadline_ms: Option<u64>,
}

impl StepConfig {
    /// [`deadline_ms`](Self::deadline_ms) as a [`Duration`].
    #[must_use]
    pub fn deadline(&self) -> Option<Duration> {
        self.deadline_ms.map(Duration::from_millis)
    }

    /// The time the step may take as a step of `chain`: its own deadline, or
    /// the chain's when it has none, and never more than the chain's.
    ///
    /// This is the one rule for the time of a step. A built chain and a
    /// report on a configuration both take it from here. [`load`] refuses a
    /// step deadline above the chain's, so the limit only ever applies to a
    /// value that was built in code.
    ///
    /// [`load`]: crate::config::load
    #[must_use]
    pub fn deadline_or(&self, chain: &ChainConfig) -> Duration {
        let whole = chain.deadline();
        self.deadline().map_or(whole, |own| own.min(whole))
    }
}

/// A target as a step writes it, `provider/model`. It stands for one target
/// per credential of that provider.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TargetRef {
    /// The name of a provider entry.
    pub provider: String,
    /// The model, as the provider names it: 1 to 200 characters, none of
    /// them whitespace, a control character or an invisible format
    /// character. It may contain a `/`, with something on both sides of it.
    pub model: String,
}

impl TargetRef {
    /// Reads `provider/model`, split at the first `/`, so that the model may
    /// itself contain one, as in `groq/canopylabs/orpheus-v1-english`.
    ///
    /// `None` when there is no `/`, when the provider part is empty, or when
    /// the model part is empty, longer than
    /// [`MAX_MODEL_LENGTH`](super::MAX_MODEL_LENGTH) characters, holds
    /// whitespace, a control character or an invisible format character
    /// (such as a zero-width space or a right-to-left override), or has
    /// nothing between two `/` or
    /// after the last one (`groq//m`, `groq/m/`). There is no error value
    /// that could carry the text, because text that is not a target may be
    /// a secret.
    ///
    /// The provider part is not checked further: whether it names a
    /// configured provider is for the caller to look up.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (provider, model) = text.split_once('/')?;
        (!provider.is_empty() && is_model(model)).then(|| Self {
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
    /// Fastest first, by a moving average of the time recent calls took.
    /// A failure that is the provider's fault is a sample too, as a slow
    /// call. [`Selector`](crate::routing::select::Selector) holds the full
    /// rule.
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
