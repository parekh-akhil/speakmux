//! The file as written: every table with its keys, every value with its place
//! in the text, and nothing checked yet beyond the type of each value.

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::Spanned;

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
}

/// `[providers.<name>]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawProvider {
    pub kind: Option<Spanned<String>>,
    pub base_url: Option<Spanned<String>>,
    pub credentials: Option<Spanned<Vec<Spanned<String>>>>,
    pub strategy: Option<Spanned<String>>,
}

/// `[chains.<name>]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawChain {
    pub kind: Option<Spanned<String>>,
    pub deadline_ms: Option<Spanned<i64>>,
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
    pub deadline_ms: Option<Spanned<i64>>,
}

/// `[retry]`, for the gateway or for one chain.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawRetry {
    pub enabled: Option<bool>,
    pub max_attempts: Option<Spanned<i64>>,
    pub base_delay_ms: Option<Spanned<i64>>,
    pub max_delay_ms: Option<Spanned<i64>>,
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
    pub quota_cooldown_ms: Option<Spanned<i64>>,
    pub auth_cooldown_ms: Option<Spanned<i64>>,
    pub failure_threshold: Option<Spanned<i64>>,
    pub failure_cooldown_ms: Option<Spanned<i64>>,
    pub max_cooldown_ms: Option<Spanned<i64>>,
}

/// `[latency]`, for the gateway or for one chain.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RawLatency {
    pub weight: Option<Spanned<f64>>,
    pub explore_one_in: Option<Spanned<i64>>,
}
