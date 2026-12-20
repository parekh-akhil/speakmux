//! The gateway's configuration file, `config.toml`: the provider entries, the
//! chains, the routing sections and the gateway's own settings (`[server]`,
//! `[server.auth]`, `[chunking]`, `[admin]`, `[store]` and `[usage]`).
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
mod chains;
pub mod edit;
mod error;
mod files;
mod gateway;
mod load;
mod names;
mod providers;
mod raw;
mod routing;
mod secret;
mod secrets;
mod sections;
mod server;
mod serving;
mod types;
mod values;

pub use admin::{AdminConfig, MAX_PATH_LENGTH, MAX_RETENTION_DAYS, StoreConfig, UsageConfig};
pub use error::{ConfigError, ConfigErrorKind, ConfigErrors, Position};
pub use files::{BACKUPS, Backup, ConfigFiles, Current, FilesError, KEPT_BACKUPS, version};
pub use load::{load, model_positions, provider_positions, target_positions};
pub use names::{
    MAX_DISPLAY_NAME_LENGTH, MAX_MODEL_LENGTH, MAX_NAME_LENGTH, MAX_SHOWN_NAME_LENGTH,
    is_entry_name, is_shown_model, is_shown_name,
};
pub use routing::{
    FallbackConfig, FallbackOverride, HealthConfig, HealthOverride, LatencyConfig, LatencyOverride,
    RetryConfig, RetryOverride,
};
pub use secret::{Origin, ProcessEnv, SecretRef, SecretSource, is_variable_name};
pub use secrets::{SECRETS_FILE, SecretsError, SecretsFile, WithSecrets, last_four};
pub use server::{AuthConfig, ChunkingConfig, ChunkingOverride, Listen, ServerConfig};
pub use types::{
    ChainConfig, ChainKind, Config, Effective, ProviderEntry, StepConfig, Strategy, TargetRef,
};
pub use values::{
    MAX_CONNECTIONS, MAX_COUNT, MAX_MILLIS, MAX_REQUEST_BYTES, MIN_EXPLORE_ONE_IN,
    MIN_REQUEST_BYTES,
};
