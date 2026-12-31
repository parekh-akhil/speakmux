//! The file as written: every table with its keys, every value with its place
//! in the text, and nothing checked yet beyond the type of each value.

use std::collections::BTreeMap;
use std::fmt;

use serde::de::value::MapAccessDeserializer;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde::{Deserialize, de};
use toml::Spanned;

use super::ChainKind;

/// A whole number as written. It holds `None` when the number does not fit in
/// 64 bits; the check of its field then reports it as out of range, as it
/// does any other number the field does not allow.
#[derive(Debug, Clone, Copy)]
pub(super) struct Whole(pub Option<i64>);

impl<'de> Deserialize<'de> for Whole {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(WholeVisitor)
    }
}

struct WholeVisitor;

impl Visitor<'_> for WholeVisitor {
    type Value = Whole;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a whole number")
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Whole, E> {
        Ok(Whole(Some(value)))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Whole, E> {
        Ok(Whole(i64::try_from(value).ok()))
    }

    fn visit_i128<E: de::Error>(self, _: i128) -> Result<Whole, E> {
        Ok(Whole(None))
    }

    fn visit_u128<E: de::Error>(self, _: u128) -> Result<Whole, E> {
        Ok(Whole(None))
    }
}

/// The whole file.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawConfig {
    pub providers: BTreeMap<Spanned<String>, RawProvider>,
    pub chains: BTreeMap<Spanned<String>, RawChain>,
    pub retry: RawRetry,
    pub fallback: RawFallback,
    pub health: RawHealth,
    pub latency: RawLatency,
    pub server: RawServer,
    pub chunking: RawChunking,
    pub streaming: RawStreaming,
    pub admin: RawAdmin,
    pub store: RawStore,
    pub usage: RawUsage,
    pub local: RawLocal,
    pub voices: RawVoices,
    pub language: RawLanguage,
    pub prices: BTreeMap<Spanned<String>, Spanned<RawPrice>>,
    pub billing: RawBilling,
    pub proxies: BTreeMap<Spanned<String>, Spanned<RawProxy>>,
    pub network: RawNetwork,
    pub metrics: RawMetrics,
    pub telemetry: RawTelemetry,
    pub agents: BTreeMap<Spanned<String>, Spanned<RawAgent>>,
}

/// `[agents.<name>]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawAgent {
    pub listen: Option<Spanned<String>>,
    pub speak: Option<Spanned<String>>,
    pub voice: Option<Spanned<String>>,
    pub language: Option<Spanned<String>>,
    pub instructions: Option<Spanned<String>>,
    pub llm: Option<Spanned<RawLlm>>,
}

/// `[agents.<name>.llm]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawLlm {
    pub base_url: Option<Spanned<String>>,
    pub model: Option<Spanned<String>>,
    pub key: Option<Spanned<String>>,
    pub proxy: Option<Spanned<String>>,
}

/// `[providers.<name>]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawProvider {
    pub kind: Option<Spanned<String>>,
    pub base_url: Option<Spanned<String>>,
    pub credentials: Option<Spanned<Vec<Spanned<String>>>>,
    pub strategy: Option<Spanned<String>>,
    pub stt_models: Option<Vec<Spanned<String>>>,
    pub tts_models: Option<Vec<Spanned<String>>>,
    pub display_name: Option<Spanned<String>>,
    pub proxy: Option<Spanned<String>>,
    pub key_proxies: BTreeMap<Spanned<String>, Spanned<String>>,
    pub passthrough: Option<Spanned<String>>,
}

impl RawProvider {
    /// The list of models the entry writes for the side `kind`.
    pub(super) fn models(&self, kind: ChainKind) -> Option<&[Spanned<String>]> {
        match kind {
            ChainKind::Stt => self.stt_models.as_deref(),
            ChainKind::Tts => self.tts_models.as_deref(),
        }
    }
}

/// `[chains.<name>]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawChain {
    pub kind: Option<Spanned<String>>,
    pub display_name: Option<Spanned<String>>,
    pub deadline_ms: Option<Spanned<Whole>>,
    pub steps: Vec<Spanned<RawStep>>,
    pub retry: RawRetry,
    pub fallback: RawFallback,
    pub health: RawHealth,
    pub latency: RawLatency,
    pub default_voice: Option<Spanned<String>>,
    pub default_language: Option<Spanned<String>>,
    pub languages: BTreeMap<Spanned<String>, Spanned<String>>,
}

/// `[[chains.<name>.steps]]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawStep {
    pub targets: Option<Spanned<Vec<Spanned<String>>>>,
    pub strategy: Option<Spanned<String>>,
    pub deadline_ms: Option<Spanned<Whole>>,
}

/// `[retry]`, for the gateway or for one chain.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawRetry {
    pub enabled: Option<bool>,
    pub max_attempts: Option<Spanned<Whole>>,
    pub base_delay_ms: Option<Spanned<Whole>>,
    pub max_delay_ms: Option<Spanned<Whole>>,
    pub honor_retry_after: Option<bool>,
}

/// `[fallback]`, for the gateway or for one chain.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawFallback {
    pub enabled: Option<bool>,
    pub on_auth: Option<bool>,
    pub on_quota: Option<bool>,
    pub on_too_large: Option<bool>,
    pub on_unsupported: Option<bool>,
    pub on_provider_error: Option<bool>,
}

/// `[health]`, for the gateway or for one chain.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawHealth {
    pub enabled: Option<bool>,
    pub quota_cooldown_ms: Option<Spanned<Whole>>,
    pub auth_cooldown_ms: Option<Spanned<Whole>>,
    pub failure_threshold: Option<Spanned<Whole>>,
    pub failure_cooldown_ms: Option<Spanned<Whole>>,
    pub max_cooldown_ms: Option<Spanned<Whole>>,
}

/// `[latency]`, for the gateway or for one chain.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawLatency {
    pub weight: Option<Spanned<f64>>,
    pub explore_one_in: Option<Spanned<Whole>>,
}

/// `[server]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawServer {
    pub listen: Option<Spanned<String>>,
    pub max_request_bytes: Option<Spanned<Whole>>,
    pub default_speech_format: Option<Spanned<String>>,
    pub direct_deadline_ms: Option<Spanned<Whole>>,
    pub header_read_timeout_ms: Option<Spanned<Whole>>,
    pub body_read_timeout_ms: Option<Spanned<Whole>>,
    pub write_timeout_ms: Option<Spanned<Whole>>,
    pub shutdown_grace_ms: Option<Spanned<Whole>>,
    pub max_connections: Option<Spanned<Whole>>,
    pub log_provider_messages: Option<bool>,
    pub auth: Option<Spanned<RawAuth>>,
}

/// `[server.auth]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawAuth {
    pub enabled: Option<Spanned<bool>>,
    pub keys: Option<Spanned<Vec<Spanned<String>>>>,
}

/// `[chunking]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawChunking {
    pub enabled: Option<bool>,
    pub max_pieces: Option<Spanned<Whole>>,
}

/// `[streaming]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawStreaming {
    pub enabled: Option<bool>,
    pub idle_timeout_ms: Option<Spanned<Whole>>,
    pub max_sessions: Option<Spanned<Whole>>,
    pub max_session_seconds: Option<Spanned<Whole>>,
    pub client_idle_seconds: Option<Spanned<Whole>>,
}

/// `[admin]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawAdmin {
    pub allow_remote: Option<bool>,
}

/// `[store]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawStore {
    pub path: Option<Spanned<String>>,
}

/// `[usage]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawUsage {
    pub enabled: Option<bool>,
    pub retention_days: Option<Spanned<Whole>>,
    pub inr_per_usd: Option<Spanned<f64>>,
}

/// `[local]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawLocal {
    pub models_dir: Option<Spanned<String>>,
    pub threads: Option<Spanned<Whole>>,
    pub keep_loaded_minutes: Option<Spanned<Whole>>,
}

/// One price of `[prices]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawPrice {
    pub unit: Option<Spanned<String>>,
    pub amount: Option<Spanned<f64>>,
    pub tokens: Option<Spanned<RawTokenRates>>,
    pub min_billed_seconds: Option<Spanned<Whole>>,
    pub prompt_addon: Option<Spanned<f64>>,
    pub as_of: Option<Spanned<String>>,
}

/// The `tokens` of a price of `[prices]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawTokenRates {
    pub audio_in: Option<Spanned<f64>>,
    pub text_in: Option<Spanned<f64>>,
    pub audio_out: Option<Spanned<f64>>,
    pub text_out: Option<Spanned<f64>>,
}

/// `[billing]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawBilling {
    pub deepgram: Option<bool>,
    pub openai: Option<Spanned<RawOpenAiBilling>>,
}

/// `[billing.openai]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawOpenAiBilling {
    pub admin_key: Option<Spanned<String>>,
    pub api_key_id: Option<Spanned<String>>,
    pub proxy: Option<Spanned<String>>,
}

/// `[proxies.<name>]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawProxy {
    pub url: Option<Spanned<String>>,
    pub username: Option<Spanned<String>>,
    pub password: Option<Spanned<String>>,
}

/// `[network]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawNetwork {
    pub proxy: Option<Spanned<String>>,
}

/// `[telemetry]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawTelemetry {
    pub enabled: Option<bool>,
}

/// `[metrics]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawMetrics {
    pub enabled: Option<bool>,
    pub key: Option<Spanned<String>>,
    pub otlp: Option<Spanned<RawOtlp>>,
}

/// `[metrics.otlp]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawOtlp {
    pub endpoint: Option<Spanned<String>>,
    pub headers: BTreeMap<Spanned<String>, Spanned<String>>,
    pub interval_seconds: Option<Spanned<Whole>>,
    pub temporality: Option<Spanned<String>>,
    pub proxy: Option<Spanned<String>>,
}

/// `[voices]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawVoices {
    pub enabled: Option<bool>,
    pub aliases: BTreeMap<Spanned<String>, BTreeMap<Spanned<String>, Spanned<RawVoice>>>,
    pub display_names: BTreeMap<Spanned<String>, Spanned<String>>,
}

/// What an alias gives for one target: a voice, or a table of voices.
#[derive(Debug)]
pub(super) enum RawVoice {
    /// `key = "voice"`.
    Plain(String),
    /// `key = { default = "voice", hi = "voice" }`.
    ByLanguage(BTreeMap<Spanned<String>, Spanned<String>>),
}

impl<'de> Deserialize<'de> for RawVoice {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(RawVoiceVisitor)
    }
}

/// What the parser says when a table it reads is a date, whose table has a key
/// no schema has.
const DATE_MARK: &str = "expected a spanned value";

struct RawVoiceVisitor;

impl<'de> Visitor<'de> for RawVoiceVisitor {
    type Value = RawVoice;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a voice, or a table of voices")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<RawVoice, E> {
        Ok(RawVoice::Plain(value.to_owned()))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<RawVoice, A::Error> {
        // A date reaches here as a table with a key of the parser's own. It is
        // a wrong type like any other, and is said so in plain words.
        BTreeMap::deserialize(MapAccessDeserializer::new(map))
            .map(RawVoice::ByLanguage)
            .map_err(|error| {
                if error.to_string().contains(DATE_MARK) {
                    de::Error::invalid_type(de::Unexpected::Other("a date or time"), &self)
                } else {
                    error
                }
            })
    }
}

/// `[language]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawLanguage {
    pub detect: Option<bool>,
    pub enforce: Option<bool>,
    pub min_share_percent: Option<Spanned<Whole>>,
    pub scripts: Option<BTreeMap<Spanned<String>, Spanned<String>>>,
}
