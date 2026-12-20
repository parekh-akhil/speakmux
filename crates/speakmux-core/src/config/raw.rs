//! The file as written: every table with its keys, every value with its place
//! in the text, and nothing checked yet beyond the type of each value.

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{Deserializer, Visitor};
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
    pub admin: RawAdmin,
    pub store: RawStore,
    pub usage: RawUsage,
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
}
