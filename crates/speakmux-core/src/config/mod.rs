//! The gateway's configuration file, `config.toml`: the provider entries, the
//! chains, the routing sections and the gateway's own settings (`[server]`,
//! `[server.auth]`, `[chunking]`, `[admin]`, `[store]` and `[usage]`).
//!
//! [`load`] reads the text of a file into a [`Config`] and refuses anything it
//! does not understand. [`Config::effective`] gives the routing sections that
//! apply to one chain. A credential or a gateway key is a [`SecretRef`], a
//! reference to an environment variable; the secret itself is read only by
//! [`SecretRef::resolve`] and is never part of a configuration value.
//! [`Config::serving_problems`] says what a file that loads still needs
//! before a server can serve it, such as a gateway key.

#[macro_use]
mod section;

mod admin;
mod chain_languages;
mod chains;
mod code;
mod error;
mod gateway;
mod language;
mod language_check;
mod load;
mod names;
mod providers;
mod raw;
mod routing;
mod secret;
mod sections;
mod server;
mod serving;
mod types;
mod values;
mod voices;
mod voices_check;

pub use admin::{AdminConfig, MAX_PATH_LENGTH, MAX_RETENTION_DAYS, StoreConfig, UsageConfig};
pub use code::{ByLanguage, MAX_LANGUAGE_CODE_LENGTH, is_language_code, same_language};
pub use error::{ConfigError, ConfigErrorKind, ConfigErrors, Position};
pub use language::{LanguageConfig, Script};
pub use load::{load, model_positions, provider_positions, target_positions};
pub use names::{
    HIDDEN_NAME, HIDDEN_VOICE, MAX_DISPLAY_NAME_LENGTH, MAX_MODEL_LENGTH, MAX_NAME_LENGTH,
    MAX_SHOWN_NAME_LENGTH, MAX_VOICE_LENGTH, is_entry_name, is_shown_model, is_shown_name,
    is_shown_voice,
};
pub use routing::{
    FallbackConfig, FallbackOverride, HealthConfig, HealthOverride, LatencyConfig, LatencyOverride,
    RetryConfig, RetryOverride,
};
pub use secret::{ProcessEnv, SecretRef, SecretSource};
pub use server::{AuthConfig, ChunkingConfig, ChunkingOverride, Listen, ServerConfig};
pub use types::{
    ChainConfig, ChainKind, Config, Effective, ProviderEntry, StepConfig, Strategy, TargetRef,
};
pub use values::{
    MAX_CONNECTIONS, MAX_COUNT, MAX_MILLIS, MAX_REQUEST_BYTES, MIN_EXPLORE_ONE_IN,
    MIN_REQUEST_BYTES,
};
pub use voices::{AliasTarget, VoiceAlias, Voices, VoicesConfig};
