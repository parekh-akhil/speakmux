//! The gateway's configuration file, `config.toml`: the provider entries, the
//! chains, the routing sections, `[voices]` and `[language]`, and the
//! gateway's own settings (`[server]`, `[server.auth]`, `[chunking]`, `[streaming]`,
//! `[admin]`, `[store]`, `[usage]`, `[local]`, `[prices]` and `[billing]`), and the
//! outbound proxies (`[proxies.<name>]` and `[network]`), `[metrics]`,
//! `[telemetry]` and the voice agents (`[agents.<name>]`).
//!
//! [`load`] reads the text of a file into a [`Config`] and refuses anything it
//! does not understand. [`Config::effective`] gives the routing sections that
//! apply to one chain. A credential or a gateway key is a [`SecretRef`], a
//! reference to an environment variable or to a key of the secrets file
//! ([`SecretsFile`]); the secret itself is read only by
//! [`SecretRef::resolve`] and is never part of a configuration value.
//! [`edit::apply`] changes the text of a file and keeps its comments, and
//! [`ConfigFiles`] writes it with a version check and backups.
//! [`Config::serving_problems`] says what a file that loads still needs
//! before a server can serve it, such as a gateway key.

#[macro_use]
mod section;

mod admin;
mod agents;
mod chain_languages;
mod chains;
mod code;
pub mod edit;
mod error;
mod files;
mod gateway;
mod language;
mod language_check;
mod load;
mod local;
mod metrics;
mod names;
mod prices;
mod providers;
mod proxies;
mod raw;
mod routing;
mod secret;
mod secrets;
mod sections;
mod server;
mod serving;
mod telemetry;
mod types;
mod values;
mod voices;
mod voices_check;

pub use admin::{
    AdminConfig, DEFAULT_INR_PER_USD, MAX_INR_PER_USD, MAX_PATH_LENGTH, MAX_RETENTION_DAYS,
    StoreConfig, UsageConfig,
};
pub use agents::{AgentConfig, LlmConfig, MAX_INSTRUCTIONS_LENGTH, Voicing};
pub use code::{ByLanguage, MAX_LANGUAGE_CODE_LENGTH, is_language_code, same_language};
pub use error::{ConfigError, ConfigErrorKind, ConfigErrors, Position};
pub use files::{BACKUPS, Backup, ConfigFiles, Current, FilesError, KEPT_BACKUPS, version};
pub use language::{LanguageConfig, Script};
pub use load::{load, model_positions, provider_positions, target_positions};
pub use local::{LOCAL_KIND, LocalConfig};
pub use metrics::{
    MAX_INTERVAL_SECONDS, MIN_INTERVAL_SECONDS, MetricsConfig, OtlpConfig, Temporality,
};
pub use names::{
    HIDDEN_NAME, HIDDEN_VOICE, MAX_DISPLAY_NAME_LENGTH, MAX_MODEL_LENGTH, MAX_NAME_LENGTH,
    MAX_SHOWN_NAME_LENGTH, MAX_VOICE_LENGTH, is_entry_name, is_shown_model, is_shown_name,
    is_shown_voice,
};
pub use prices::{
    BillingConfig, MAX_MIN_BILLED_SECONDS, MAX_PRICE, OpenAiBilling, PricesConfig, UNITS,
    is_openai_key_id,
};
pub use proxies::{
    DIRECT, MAX_USERNAME_LENGTH, NetworkConfig, PROXY_VARIABLES, ProxyChoice, ProxyConfig,
    ProxyRoute, ProxyUser, is_this_computer,
};
pub use routing::{
    FallbackConfig, FallbackOverride, HealthConfig, HealthOverride, LatencyConfig, LatencyOverride,
    RetryConfig, RetryOverride,
};
pub use secret::{Origin, ProcessEnv, SecretRef, SecretSource, is_variable_name};
pub use secrets::{
    SECRETS_FILE, SecretsError, SecretsFile, WithSecrets, folder_of, last_four, write_private,
};
pub use server::{
    AuthConfig, ChunkingConfig, ChunkingOverride, Listen, ServerConfig, StreamingConfig,
    StreamingOverride,
};
pub use telemetry::TelemetryConfig;
pub use types::{
    ChainConfig, ChainKind, Config, Effective, Passthrough, ProviderEntry, StepConfig, Strategy,
    TargetRef,
};
pub use values::{
    MAX_CONNECTIONS, MAX_COUNT, MAX_MILLIS, MAX_REQUEST_BYTES, MIN_EXPLORE_ONE_IN,
    MIN_REQUEST_BYTES,
};
pub use voices::{AliasTarget, VoiceAlias, Voices, VoicesConfig};
