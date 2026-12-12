//! The gateway's configuration file, `config.toml`: the provider entries, the
//! chains and the routing sections.
//!
//! [`load`] reads the text of a file into a [`Config`] and refuses anything it
//! does not understand. [`Config::effective`] gives the routing sections that
//! apply to one chain. A credential is a [`SecretRef`], a reference to an
//! environment variable; the secret itself is read only by
//! [`SecretRef::resolve`] and is never part of a configuration value.

mod chains;
mod error;
mod load;
mod names;
mod providers;
mod raw;
mod routing;
mod secret;
mod sections;
mod types;
mod values;

pub use error::{ConfigError, ConfigErrorKind, ConfigErrors, Position};
pub use load::{load, provider_positions, target_positions};
pub use names::{
    MAX_MODEL_LENGTH, MAX_NAME_LENGTH, MAX_SHOWN_NAME_LENGTH, is_entry_name, is_shown_name,
};
pub use routing::{
    FallbackConfig, FallbackOverride, HealthConfig, HealthOverride, LatencyConfig, LatencyOverride,
    RetryConfig, RetryOverride,
};
pub use secret::{ProcessEnv, SecretRef, SecretSource};
pub use types::{
    ChainConfig, ChainKind, Config, Effective, ProviderEntry, StepConfig, Strategy, TargetRef,
};
pub use values::{MAX_COUNT, MAX_MILLIS, MIN_EXPLORE_ONE_IN};
