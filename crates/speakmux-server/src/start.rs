//! Everything the server does before it listens: the checks of the
//! configuration and the building of every provider and chain.

use std::fmt::Display;

use speakmux_core::config::{Config, ConfigError, SecretSource, load};
use speakmux_core::routing::chain::{build_all, build_direct};
use speakmux_providers::registry::{direct_models, targets};

use crate::app::AppState;
use crate::auth::GatewayKeys;
use crate::{ConfigFile, ServeError};

/// Builds the state of a server for `file`, with the secrets of `env`, in
/// this order: the configuration is loaded ([`load`]), then checked for
/// what serving needs ([`Config::serving_problems`]); the registry builds a
/// provider for every credential ([`targets`]), then lists the models each
/// entry serves directly ([`direct_models`]); the voices of every
/// text-to-speech model are asked for once; every chain of the
/// configuration and every direct chain is built; the gateway keys are
/// read; and `max_request_bytes` is checked to fit this platform's sizes.
///
/// It stops at the first stage that finds a problem, with every problem of
/// that stage, so that nothing is half started.
///
/// # Errors
///
/// Returns [`ServeError::Refused`] with one line per problem, each printed
/// as `check-config` prints it: what [`load`] refuses; a gateway key or a
/// credential whose variable is not set, and authentication on without a
/// key; a provider entry the registry cannot build or a model it does not
/// serve; a chain that cannot be built; and a `max_request_bytes` larger
/// than this platform can hold in memory. A message names a variable,
/// never its value.
pub async fn prepare(file: ConfigFile<'_>, env: &dyn SecretSource) -> Result<AppState, ServeError> {
    let ConfigFile { text, name } = file;
    let config = load(text, name).map_err(|errors| refused_config(errors.into_iter().collect()))?;
    let serving = config.serving_problems(text, name, env);
    if !serving.is_empty() {
        return Err(refused_config(serving));
    }
    let providers = targets(&config, env)
        .map_err(|errors| refused(name, errors))?
        .providers();
    let direct = direct_models(&config).map_err(|errors| refused(name, errors))?;
    let providers = providers.load_voices(&config, &direct).await;
    let chains = build_all(&config, &providers).map_err(|errors| refused(name, errors))?;
    let direct =
        build_direct(&config, &providers, &direct).map_err(|errors| refused(name, errors))?;
    let keys = gateway_keys(&config, env, name)?;
    let max_body = usize::try_from(config.server.max_request_bytes)
        .map_err(|_| refused(name, [TOO_LARGE_FOR_PLATFORM]))?;
    Ok(AppState::new(chains, direct, keys, config.server, max_body))
}

const TOO_LARGE_FOR_PLATFORM: &str =
    "`max_request_bytes` in `[server]` is larger than this platform can hold in memory";

/// The gateway keys while authentication is on, `None` while it is off.
/// `file` names the configuration in messages.
fn gateway_keys(
    config: &Config,
    env: &dyn SecretSource,
    file: &str,
) -> Result<Option<GatewayKeys>, ServeError> {
    let auth = &config.server.auth;
    if !auth.enabled {
        return Ok(None);
    }
    GatewayKeys::resolve(&auth.keys, env)
        .map(Some)
        .map_err(|errors| refused(file, errors))
}

/// The errors of the configuration, printed with their file and place,
/// those without a place first and the others in file order.
fn refused_config(mut errors: Vec<ConfigError>) -> ServeError {
    errors.sort_by_key(|error| error.position);
    ServeError::Refused {
        problems: errors.iter().map(ToString::to_string).collect(),
    }
}

/// Problems that have no place in the file, each printed after the name of
/// the file.
fn refused<E: Display>(file: &str, errors: impl IntoIterator<Item = E>) -> ServeError {
    ServeError::Refused {
        problems: errors
            .into_iter()
            .map(|error| format!("{file}: {error}"))
            .collect(),
    }
}
