//! Everything the server does before it serves: the checks of the
//! configuration, the building of every provider, the listener, and the
//! building of every chain.

use std::collections::BTreeMap;
use std::fmt::{self, Display};
use std::sync::Arc;

use axum::http::{HeaderMap, HeaderName, HeaderValue};
use speakmux_core::config::{
    Config, ConfigError, ConfigErrorKind, Position, SecretSource, ServerConfig, load,
};
use speakmux_core::outbound::Clients;
use speakmux_core::routing::chain::{ModelInfo, Providers, build_all, build_direct};
use speakmux_providers::chat::ChatModel;
use speakmux_providers::check::{WRONG_SIDE, file_problems, metrics_warnings};
use speakmux_providers::registry::{self, direct_models, targets};
use tokio::net::TcpListener;

use crate::admin::{self, Admin};
use crate::app::{Agents, AppState, Counted, Passing, Source};
use crate::auth::GatewayKeys;
use crate::daily_bills::OpenAiReader;
use crate::live::{LeftOut, ProviderHook, Reload};
use crate::metrics::otlp::{Latest, Target};
use crate::metrics::{Door, Metrics};
use crate::realtime::Places;
use crate::telemetry::Telemetry;
use crate::usage::UsageLog;
use crate::{ConfigFile, ServeError};

#[path = "start_voices.rs"]
mod voices;

/// A configuration that passed every check that needs no network, with a
/// provider built for every credential: what is left to start a server is
/// to [`bind`](Checked::bind) its address and make it
/// [`ready`](Checked::ready).
pub struct Checked {
    config: Config,
    text: String,
    file: String,
    admin: Option<Admin>,
    providers: Providers,
    /// The HTTP clients of the configuration's ways out.
    clients: Clients,
    direct: BTreeMap<String, Vec<ModelInfo>>,
    keys: Option<GatewayKeys>,
    env: Option<Arc<dyn SecretSource + Send + Sync>>,
    hook: Option<ProviderHook>,
    /// The usage log of the state this one comes after, on a reload.
    usage: Option<UsageLog>,
    /// What is left out for a command that answers itself.
    left_out: LeftOut,
    /// The live transcriptions that are open, those of the state before on
    /// a reload.
    sessions: Places,
    /// Authentication on with no gateway key in the file: served only with
    /// the access keys of an admin API's store.
    no_keys: Option<ConfigError>,
    /// The resolved admin key of `[billing.openai]`.
    openai_reader: Option<OpenAiReader>,
    /// The provider's own API of each entry that has pass-through on.
    passing: Passing,
    /// The language model of each voice agent.
    agents: Agents,
    /// The resolved secrets of `[metrics]`, while it is on.
    monitoring: Option<Monitoring>,
    /// The metrics of the state this one comes after, on a reload.
    metrics: Option<Metrics>,
    /// The metrics of the state that serves, shared by all of a gateway.
    latest: Latest,
    /// What the usage counts go by, that of the state before on a reload.
    telemetry: Telemetry,
}

/// The resolved secrets of `[metrics]`: the key that reading takes, and the
/// headers of each sending.
struct Monitoring {
    keys: Option<GatewayKeys>,
    headers: HeaderMap,
}

/// Checks the configuration `file`, with the secrets of `env`, in this
/// order, without any call over the network: the configuration is loaded
/// ([`load`]), then checked for what serving needs
/// ([`Config::serving_problems`]); the registry builds a provider for every
/// credential ([`targets`]), then lists the models each entry serves
/// directly ([`direct_models`]); and the gateway keys are read.
///
/// It stops at the first stage that finds a problem, with every problem of
/// that stage, so that nothing is half started.
///
/// # Errors
///
/// Returns [`ServeError::Refused`] with one line per problem, each printed
/// as `check-config` prints it: what [`load`] refuses; a gateway key or a
/// credential whose variable is not set; a chain target whose provider's
/// kind has no side of the chain's kind (an `openai` entry in a speech
/// chain); a provider entry the registry cannot build or a model it does
/// not serve. A message names a variable, never its value. Authentication on with no key in the file is refused
/// by [`Checked::ready`] when the state has no admin API, whose store keeps
/// the access keys of apps.
pub fn check(file: ConfigFile<'_>, env: &dyn SecretSource) -> Result<Checked, ServeError> {
    let ConfigFile { text, name } = file;
    let config = load(text, name).map_err(|errors| refused_config(errors.into_iter().collect()))?;
    let (no_keys, serving): (Vec<_>, Vec<_>) = config
        .serving_problems(text, name, env)
        .into_iter()
        .partition(|error| error.kind == ConfigErrorKind::NoKeys);
    if !serving.is_empty() {
        return Err(refused_config(serving));
    }
    let wrong_side: Vec<String> = file_problems(&config, text, &registry::sides)
        .into_iter()
        .filter(|problem| problem.code == WRONG_SIDE)
        .map(|problem| problem.printed(name))
        .collect();
    if !wrong_side.is_empty() {
        return Err(ServeError::Refused {
            problems: wrong_side,
        });
    }
    let targets = targets(&config, env).map_err(|errors| refused(name, errors))?;
    let (providers, clients) = (targets.providers(), targets.clients().clone());
    let passing = targets.passing().clone();
    let direct = direct_models(&config).map_err(|errors| refused_at(name, errors.placed(text)))?;
    let keys = gateway_keys(&config, env, name)?;
    let openai_reader = match &config.billing.openai {
        None => None,
        Some(openai) => Some(OpenAiReader {
            admin_key: openai
                .admin_key
                .resolve(env)
                .map_err(|error| refused(name, [error.message]))?,
            api_key_id: openai.api_key_id.clone(),
        }),
    };
    let agents = agents(&config, &clients, env, name)?;
    let monitoring = monitoring(&config, env, name)?;
    Ok(Checked {
        config,
        text: text.to_owned(),
        file: name.to_owned(),
        admin: None,
        providers,
        clients,
        direct,
        keys,
        env: None,
        hook: None,
        usage: None,
        left_out: LeftOut::default(),
        sessions: Places::default(),
        no_keys: no_keys.into_iter().next(),
        openai_reader,
        passing,
        agents,
        monitoring,
        metrics: None,
        latest: Latest::default(),
        telemetry: Telemetry::of(env),
    })
}

/// Builds the state of a server for `file`, with the secrets of `env`:
/// [`check`], then [`Checked::ready`], without a listener.
///
/// # Errors
///
/// Returns [`ServeError::Refused`] with every problem of the first stage
/// that finds one, as [`check`] and [`Checked::ready`] say.
pub async fn prepare(file: ConfigFile<'_>, env: &dyn SecretSource) -> Result<AppState, ServeError> {
    check(file, env)?.ready().await
}

impl Checked {
    /// The settings of `[server]`.
    #[must_use]
    pub fn server(&self) -> &ServerConfig {
        &self.config.server
    }

    /// The configuration.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The same configuration with the admin API of `admin`, which the
    /// state will have: without one, `/admin/api/` answers nothing.
    #[must_use]
    pub fn with_admin(self, admin: Admin) -> Self {
        Self {
            admin: Some(admin),
            ..self
        }
    }

    /// The same configuration with its providers changed by `change`, before
    /// their voices are asked for and the chains are built: for a program
    /// that serves providers of its own next to those of the registry.
    #[must_use]
    pub fn with_providers(self, change: impl FnOnce(Providers) -> Providers) -> Self {
        Self {
            providers: change(self.providers),
            ..self
        }
    }

    /// The same configuration with its providers changed by `hook`, now and
    /// at every reload: [`with_providers`](Self::with_providers) for a hook
    /// that a reload applies again.
    #[must_use]
    pub fn with_provider_hook(self, hook: ProviderHook) -> Self {
        let providers = hook(self.providers);
        Self {
            providers,
            hook: Some(hook),
            ..self
        }
    }

    /// The same configuration, able to reload: with the admin API of a
    /// gateway started from a configuration file, [`app`](crate::app)
    /// serves each request with the newest state, and the web page may save
    /// settings and reload the file. `env` is where `env:NAME` is read at
    /// each reload; the secrets file next to the configuration is read
    /// again each time.
    #[must_use]
    pub fn reloads_with(self, env: Arc<dyn SecretSource + Send + Sync>) -> Self {
        Self {
            env: Some(env),
            ..self
        }
    }

    /// The same configuration with other usage counts, for their tests.
    #[cfg(test)]
    pub(crate) fn with_telemetry(self, telemetry: Telemetry) -> Self {
        Self { telemetry, ..self }
    }

    /// The same configuration for a command that reads or changes settings
    /// while no gateway runs ([`Inside`](crate::Inside)): no usage is logged,
    /// and unless `voices`, none are asked for, now or after a change.
    #[must_use]
    pub(crate) fn inside(self, voices: bool) -> Self {
        Self {
            left_out: LeftOut {
                usage: true,
                voices: !voices,
            },
            ..self
        }
    }

    /// The same configuration as the one to follow `now` on a reload: with
    /// its usage log and with `reload`, whose hook changes the providers.
    pub(crate) fn after(self, now: &AppState, reload: Reload) -> Self {
        let providers = match &reload.hook {
            Some(hook) => hook(self.providers),
            None => self.providers,
        };
        Self {
            providers,
            env: Some(reload.env),
            hook: reload.hook,
            usage: now.usage().cloned(),
            metrics: now.metrics().map(|(metrics, _)| metrics.clone()),
            latest: now.latest_metrics().clone(),
            telemetry: now.telemetry().clone(),
            left_out: reload.left_out,
            sessions: now.sessions().clone(),
            ..self
        }
    }

    /// Opens the listener on the address of `listen`. A port of 0 lets the
    /// system choose one; the listener's `local_addr` says which. No
    /// connection is taken until the listener is [`run`](crate::run).
    ///
    /// # Errors
    ///
    /// Returns [`ServeError::Bind`] when the address cannot be bound, for
    /// example because another program holds the port.
    pub async fn bind(&self) -> Result<TcpListener, ServeError> {
        let listen = &self.config.server.listen;
        TcpListener::bind(listen.addr())
            .await
            .map_err(|source| ServeError::Bind {
                file: self.file.clone(),
                listen: listen.to_string(),
                source,
            })
    }

    /// The state of the server: the models on this computer are given what the
    /// admin state runs them with, and the voices made from a recording are put
    /// behind their names; the voices of every text-to-speech model
    /// are asked for once, over the network, then every chain of the
    /// configuration and every direct chain is built. A voice that an alias
    /// names for a target and the provider's list lacks is a warning in the
    /// log, one line for each, and the start goes on.
    ///
    /// # Errors
    ///
    /// Returns [`ServeError::Refused`] with one line per chain that cannot
    /// be built, each after the name of the file.
    pub async fn ready(self) -> Result<AppState, ServeError> {
        let Self {
            config,
            text,
            file,
            admin,
            providers,
            clients,
            direct,
            keys,
            env,
            hook,
            usage,
            left_out,
            sessions,
            no_keys,
            openai_reader,
            passing,
            agents,
            monitoring,
            metrics,
            latest,
            telemetry,
        } = self;
        if let (None, Some(no_keys)) = (&admin, no_keys) {
            return Err(refused_config(vec![no_keys]));
        }
        let providers = match &admin {
            Some(admin) => {
                let providers = admin::run_local_models(providers, &config, admin);
                admin::run_cloned_voices(providers, &config, admin)
            }
            None => providers,
        };
        let providers = if left_out.voices {
            providers
        } else {
            providers.load_voices(&config, &direct).await
        };
        let chains = build_all(&config, &providers).map_err(|errors| refused(&file, errors))?;
        let direct =
            build_direct(&config, &providers, &direct).map_err(|errors| refused(&file, errors))?;
        for warning in voices::unlisted(&config, &chains, &direct) {
            tracing::warn!("{warning}");
        }
        if !left_out.usage {
            for warning in metrics_warnings(&config) {
                tracing::warn!("{warning}");
            }
        }
        // `max_request_bytes` is at most 1 GiB (`MAX_REQUEST_BYTES`), which
        // fits the `usize` of every platform Rust supports with a network,
        // so the fallback is never taken.
        let max_body = usize::try_from(config.server.max_request_bytes).unwrap_or(usize::MAX);
        // The usage log needs the store of the admin API and a running
        // runtime, which this function has.
        let usage = admin
            .as_ref()
            .filter(|_| config.usage.enabled && !left_out.usage)
            .map(|admin| {
                usage.unwrap_or_else(|| UsageLog::start(admin.store(), config.usage.retention_days))
            });
        let metrics = monitoring
            .filter(|_| !left_out.usage)
            .map(|monitoring| Counted {
                numbers: metrics.unwrap_or_default(),
                door: Door::new(monitoring.keys),
                target: config.metrics.otlp.as_ref().and_then(|otlp| {
                    Some(Target {
                        // Loading the configuration made sure that the proxy
                        // is there.
                        http: clients.get(config.route_of_otlp(otlp))?.clone(),
                        address: otlp.address(),
                        headers: monitoring.headers,
                        interval: otlp.interval(),
                        temporality: otlp.temporality,
                        sessions: sessions.clone(),
                        usage: usage.clone(),
                    })
                }),
            });
        let reload = env.map(|env| Reload {
            env,
            hook,
            left_out,
        });
        let source = Source {
            config,
            text,
            file,
            admin,
            usage,
            reload,
            providers,
            clients,
            openai_reader,
            sessions,
            passing,
            agents,
            metrics,
            latest,
            telemetry,
        };
        Ok(AppState::new(chains, direct, keys, source, max_body))
    }
}

impl fmt::Debug for Checked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Checked")
            .field("file", &self.file)
            .field("server", &self.config.server)
            .field("keys", &self.keys)
            .field("admin", &self.admin)
            .finish_non_exhaustive()
    }
}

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

/// The language model of each voice agent of `config`, with its key.
fn agents(
    config: &Config,
    clients: &Clients,
    env: &dyn SecretSource,
    file: &str,
) -> Result<Agents, ServeError> {
    let mut agents = Agents::new();
    for (name, agent) in &config.agents {
        let llm = &agent.llm;
        let key = llm
            .key
            .as_ref()
            .map(|key| key.resolve(env))
            .transpose()
            .map_err(|error| refused(file, [error.message]))?;
        // Loading the configuration made sure that the proxy is there.
        let Some(http) = clients.get(config.route_of_llm(llm)) else {
            continue;
        };
        let model = ChatModel::new(http.clone(), llm.address(), llm.model.clone(), key);
        agents.insert(name.clone(), model);
    }
    Ok(agents)
}

/// The secrets of `[metrics]` while it is on. `file` names the configuration
/// in messages, none of which holds a value.
fn monitoring(
    config: &Config,
    env: &dyn SecretSource,
    file: &str,
) -> Result<Option<Monitoring>, ServeError> {
    if !config.metrics.enabled {
        return Ok(None);
    }
    let keys = config
        .metrics
        .key
        .as_ref()
        .map(|key| GatewayKeys::resolve(std::slice::from_ref(key), env))
        .transpose()
        .map_err(|errors| refused(file, errors))?;
    let mut headers = HeaderMap::new();
    for (name, value) in config.metrics.otlp.iter().flat_map(|otlp| &otlp.headers) {
        let secret = value
            .resolve(env)
            .map_err(|error| refused(file, [error.message]))?;
        let header = HeaderName::from_bytes(name.as_bytes())
            .ok()
            .zip(HeaderValue::from_str(secret.expose()).ok());
        let Some((name, mut value)) = header else {
            return Err(refused(
                file,
                [format!(
                    "header `{name}` of `[metrics.otlp]`: the value of `{value}` cannot be sent \
                     in a header"
                )],
            ));
        };
        value.set_sensitive(true);
        headers.insert(name, value);
    }
    Ok(Some(Monitoring { keys, headers }))
}

/// The errors of the configuration, printed with their file and place,
/// those without a place first and the others in file order.
fn refused_config(mut errors: Vec<ConfigError>) -> ServeError {
    errors.sort_by_key(|error| error.position);
    ServeError::Refused {
        problems: errors.iter().map(ToString::to_string).collect(),
    }
}

/// Problems with their place in the file, when that is known, printed as
/// [`refused_config`] prints those of the configuration and in the same
/// order.
fn refused_at<E: Display>(file: &str, mut errors: Vec<(Option<Position>, E)>) -> ServeError {
    errors.sort_by_key(|(position, _)| *position);
    let line = |(position, error): (Option<Position>, E)| match position {
        Some(at) => format!("{file}:{}:{}: {error}", at.line, at.column),
        None => format!("{file}: {error}"),
    };
    ServeError::Refused {
        problems: errors.into_iter().map(line).collect(),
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
