//! What is wrong with a configuration file, and what may be a mistake, as
//! data: `speakmux check-config` prints it, and the web page's Health check
//! shows it, so the two never disagree.
//!
//! [`check`] loads a file, then adds what the registry refuses of it
//! ([`file_problems`]) and what serving it needs
//! ([`Config::serving_problems`]). [`warnings`] lists what is valid and may
//! still be a mistake. No problem and no warning holds a secret, and a model
//! that may be one is not shown.

use std::collections::BTreeSet;

use speakmux_core::config::{
    AgentConfig, ChainKind, Config, ConfigError, ConfigErrorKind, Passthrough, Position,
    ProviderEntry, ProxyRoute, SecretSource, TargetRef, Voicing, is_shown_model, is_this_computer,
    load, provider_positions, target_positions,
};

use crate::registry::{self, RegistryErrorKind, Sides};

/// The code of a target whose provider's kind does not serve the kind of its
/// chain.
pub const WRONG_SIDE: &str = "wrong_side";

/// The code of a warning about a model the manifest does not list.
pub const UNLISTED_MODEL: &str = "unlisted_model";

/// What a report prints in place of a model that may be a secret.
pub const HIDDEN_MODEL: &str = "(a model not shown because it may be a secret)";

/// One problem of a configuration file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Where it is in the file, when that is known.
    pub position: Option<Position>,
    /// A stable name for what is wrong, in lowercase with underscores: a
    /// [`ConfigErrorKind::code`], a [`RegistryErrorKind::code`] or
    /// [`WRONG_SIDE`].
    pub code: &'static str,
    /// What is wrong and what is allowed, without the name of the file.
    pub message: String,
}

impl Problem {
    /// The problem `error` of the configuration.
    #[must_use]
    pub fn of(error: &ConfigError) -> Self {
        Self {
            position: error.position,
            code: error.kind.code(),
            message: error.message.clone(),
        }
    }

    /// The problem printed as `file:line:column: message`, or as
    /// `file: message` when its place is not known.
    #[must_use]
    pub fn printed(&self, file: &str) -> String {
        match self.position {
            Some(at) => format!("{file}:{}:{}: {}", at.line, at.column, self.message),
            None => format!("{file}: {}", self.message),
        }
    }
}

/// A file that loads and can be served, as far as can be told without a
/// call over the network.
#[derive(Debug, Clone)]
pub struct Checked {
    /// The configuration.
    pub config: Config,
    /// The gateway keys and credentials whose variable is not set where the
    /// check ran: not a problem of the file, because it may be served on
    /// another machine, but `serve` would refuse to start here.
    pub unset: Vec<ConfigError>,
    /// Whether authentication is on and the file lists no gateway key. Not
    /// a problem of the file, because `serve` takes the access keys made on
    /// the web page, but until one is made no app is served.
    pub no_gateway_key: bool,
}

/// Checks `text`, the content of the file shown as `file`, with the sides of
/// each kind as the registry declares them: [`check_with`].
///
/// # Errors
///
/// Returns every problem, as [`check_with`] says.
pub fn check(text: &str, file: &str, env: &dyn SecretSource) -> Result<Checked, Vec<Problem>> {
    check_with(text, file, env, &registry::sides)
}

/// Checks `text`, the content of the file shown as `file`, with the sides
/// each provider kind serves given by `sides`.
///
/// # Errors
///
/// Returns what [`load`] refuses, in the order it gives them. A file that
/// loads may still have problems: what the registry refuses of it
/// ([`file_problems`]), and what [`Config::serving_problems`] finds other
/// than a variable that is not set and authentication on with no gateway
/// key ([`Checked::no_gateway_key`]). Those come in file order, the ones
/// without a place first.
pub fn check_with(
    text: &str,
    file: &str,
    env: &dyn SecretSource,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Result<Checked, Vec<Problem>> {
    let config = load(text, file).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Problem::of(&error))
            .collect::<Vec<_>>()
    })?;
    let mut problems = file_problems(&config, text, sides);
    let (unset, serving): (Vec<_>, Vec<_>) = config
        .serving_problems(text, file, env)
        .into_iter()
        .partition(|error| error.kind == ConfigErrorKind::SecretNotSet);
    let (no_keys, serving): (Vec<_>, Vec<_>) = serving
        .into_iter()
        .partition(|error| error.kind == ConfigErrorKind::NoKeys);
    problems.extend(serving.iter().map(Problem::of));
    if problems.is_empty() {
        return Ok(Checked {
            config,
            unset,
            no_gateway_key: !no_keys.is_empty(),
        });
    }
    problems.sort_by_key(|problem| problem.position);
    Err(problems)
}

/// What the provider registry refuses of `config`, loaded from `text`: its
/// provider entries and their models, then the targets its chains cannot
/// use, given the sides of each kind by `sides`, then the models its agents
/// cannot. In the order found.
#[must_use]
pub fn file_problems(
    config: &Config,
    text: &str,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Vec<Problem> {
    let mut problems = provider_problems(config, text);
    problems.extend(model_problems(config, text));
    problems.extend(side_problems(config, text, sides));
    problems.extend(agent_problems(config));
    problems
}

/// The models that an agent names directly, as `provider/model`, and that its
/// provider entry does not serve for that side. An app could not name them
/// either.
fn agent_problems(config: &Config) -> Vec<Problem> {
    let Ok(direct) = registry::direct_models(config) else {
        // A problem of an entry, reported for the entry.
        return Vec::new();
    };
    let problem = |(name, agent): (&String, &AgentConfig), key: &str, side| {
        let named = if side == ChainKind::Stt {
            &agent.listen
        } else {
            &agent.speak
        };
        let Voicing::Model(TargetRef { provider, model }) = named else {
            return None;
        };
        let served = direct
            .get(provider)?
            .iter()
            .any(|known| known.id == *model && known.kind == side);
        (!served).then(|| Problem {
            position: None,
            code: WRONG_SIDE,
            message: format!(
                "agent `{name}`: `{key}` names the model `{provider}/{}`, which the gateway does \
                 not serve for `{side}`: add it to `{side}_models` of the provider, or name a chain",
                shown(model)
            ),
        })
    };
    let agents = config.agents.iter();
    agents
        .flat_map(|agent| {
            [
                problem(agent, "listen", ChainKind::Stt),
                problem(agent, "speak", ChainKind::Tts),
            ]
        })
        .flatten()
        .collect()
}

/// What the provider registry refuses of the provider entries, which
/// [`load`] does not check: each problem at the place where the name of its
/// entry is written.
fn provider_problems(config: &Config, text: &str) -> Vec<Problem> {
    let positions = provider_positions(text);
    let problem = |(name, entry): (&String, &ProviderEntry)| {
        let error = registry::check(&entry.kind, entry.base_url.as_ref()).err()?;
        Some(Problem {
            position: positions.get(name).copied(),
            code: error.kind().code(),
            message: format!("provider `{name}`: {}", error.message()),
        })
    };
    config.providers.iter().filter_map(problem).collect()
}

/// The models of the provider entries that the registry refuses, each at
/// the place where it is written. An entry whose kind no adapter has is
/// left out: that is a problem of the entry, reported for the entry.
fn model_problems(config: &Config, text: &str) -> Vec<Problem> {
    let Err(errors) = registry::direct_models(config) else {
        return Vec::new();
    };
    errors
        .placed(text)
        .into_iter()
        .filter(|(_, error)| error.kind() != RegistryErrorKind::UnknownKind)
        .map(|(position, error)| Problem {
            position,
            code: error.kind().code(),
            message: error.to_string(),
        })
        .collect()
}

/// The targets a chain cannot use: each target whose provider entry is of a
/// kind that does not serve the kind of the chain, at the place where the
/// target is written. A target whose provider entry has a kind that `sides`
/// does not know is left out: that is a problem of the entry.
fn side_problems(
    config: &Config,
    text: &str,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Vec<Problem> {
    let positions = target_positions(text);
    let mut problems = Vec::new();
    for (name, chain) in &config.chains {
        let written = chain.steps.iter().enumerate().flat_map(|(step, config)| {
            let targets = config.targets.iter().enumerate();
            targets.map(move |(place, target)| (step, place, target))
        });
        for (step, place, target) in written {
            let Some(message) = wrong_side(name, chain.kind, target, config, sides) else {
                continue;
            };
            let steps = positions.get(name);
            let at = steps.and_then(|steps| steps.get(step)?.get(place));
            problems.push(Problem {
                position: at.copied(),
                code: WRONG_SIDE,
                message,
            });
        }
    }
    problems
}

/// What is wrong with `target` in the chain named `chain`, of kind `kind`,
/// when the kind of its provider entry does not serve that kind of chain.
fn wrong_side(
    chain: &str,
    kind: ChainKind,
    target: &TargetRef,
    config: &Config,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Option<String> {
    let entry = config.providers.get(&target.provider)?;
    let served = sides(&entry.kind)?;
    let message = || {
        format!(
            "chain `{chain}` is of kind `{kind}` and cannot use its target `{target}`: provider \
             `{}` is of kind `{}`, which has no `{kind}` side",
            target.provider, entry.kind
        )
    };
    (!served.serves(kind)).then(message)
}

/// Something valid that may still be a mistake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// A stable name for it: [`UNLISTED_MODEL`].
    pub code: &'static str,
    /// The chain it is about.
    pub chain: String,
    /// What may be wrong and why it is not refused.
    pub message: String,
}

/// One warning for each target of each chain of `config` whose model the
/// manifest of its provider's kind does not list for the side of the chain
/// ([`registry::lists`]), once for a chain however many steps name it. A
/// model that may be a secret is not shown.
#[must_use]
pub fn warnings(config: &Config) -> Vec<Warning> {
    let mut warnings = Vec::new();
    for (name, chain) in &config.chains {
        let mut seen = BTreeSet::new();
        for target in chain.steps.iter().flat_map(|step| &step.targets) {
            let first = seen.insert((&target.provider, &target.model));
            let warning = unlisted(name, chain.kind, target, config);
            warnings.extend(warning.filter(|_| first));
        }
    }
    warnings
}

fn unlisted(chain: &str, side: ChainKind, target: &TargetRef, config: &Config) -> Option<Warning> {
    let TargetRef { provider, model } = target;
    let kind = &config.providers.get(provider)?.kind;
    if registry::lists(kind, side, model)? {
        return None;
    }
    let words = match side {
        ChainKind::Stt => "speech to text",
        ChainKind::Tts => "text to speech",
    };
    Some(Warning {
        code: UNLISTED_MODEL,
        chain: chain.to_owned(),
        message: format!(
            "chain `{chain}`: the target `{provider}/{}` names a model that the manifest of kind \
             `{kind}` does not list for {words}. Check the name: the gateway knows no limits of \
             such a model and calls the provider with it all the same.",
            shown(model)
        ),
    })
}

/// What pass-through lets the apps of `config` do beyond speech, once for
/// each entry that has it on. Each is valid, and may be what is wanted.
#[must_use]
pub fn pass_through_warnings(config: &Config) -> Vec<String> {
    let mut warnings = Vec::new();
    for (name, entry) in &config.providers {
        match entry.passthrough {
            Passthrough::Off => {}
            Passthrough::All => warnings.push(format!(
                "provider `{name}`: `passthrough = \"all\"` lets an app call every address of the \
                 provider with your key there, also those that read, change or delete what your \
                 account holds. `\"speech\"` reaches its speech endpoints only."
            )),
            Passthrough::Speech if entry.kind == "gemini" => warnings.push(format!(
                "provider `{name}`: Gemini makes speech and text at the same addresses, so with \
                 pass-through an app can also chat with its models on your account."
            )),
            Passthrough::Speech => {}
        }
    }
    let on = config
        .providers
        .values()
        .any(|entry| entry.passthrough != Passthrough::Off);
    if on && !config.server.auth.enabled {
        warnings.push(
            "authentication is off and pass-through is on: every program on this computer can use \
             your provider accounts through it."
                .to_owned(),
        );
    }
    warnings
}

/// What the proxies of `config` let others read: a password sent to a proxy
/// unencrypted, once for each such proxy, and a provider at an `http://`
/// address that is reached through a proxy, which then sees the key and the
/// speech. Each is valid, and right on a network that is trusted.
#[must_use]
pub fn proxy_warnings(config: &Config) -> Vec<String> {
    let passwords = config
        .proxies
        .iter()
        .filter(|(_, proxy)| proxy.password.is_some() && proxy.is_unencrypted())
        .map(|(name, _)| {
            format!(
                "proxy `{name}`: its password is sent to it unencrypted, so whoever is on the \
                 network between can read it. An `https://` address does not have this, when the \
                 proxy has one."
            )
        });
    let providers = config.providers.iter().filter_map(|(name, entry)| {
        if entry
            .base_url
            .as_ref()
            .is_none_or(|url| url.scheme() != "http")
        {
            return None;
        }
        let proxy = entry
            .credentials
            .iter()
            .find_map(|key| match config.route_of(name, key) {
                ProxyRoute::Named(proxy) => Some(proxy),
                ProxyRoute::Environment | ProxyRoute::Direct => None,
            })?;
        Some(format!(
            "provider `{name}`: its address is `http://`, so the proxy `{proxy}` can read its key \
             and the speech."
        ))
    });
    passwords.chain(providers).collect()
}

/// What sending the metrics of `config` lets others read: a header, which may
/// be a key, that goes to a collector unencrypted. It is valid, and right on
/// a network that is trusted.
#[must_use]
pub fn metrics_warnings(config: &Config) -> Vec<String> {
    let metrics = &config.metrics;
    let sent = metrics.otlp.iter().filter(|otlp| {
        metrics.enabled
            && !otlp.headers.is_empty()
            && otlp.endpoint.scheme() == "http"
            && !is_this_computer(&otlp.endpoint)
    });
    sent.map(|_| {
        "`[metrics.otlp]`: its headers are sent unencrypted, so whoever is on the network between \
         can read them. An `https://` address does not have this."
            .to_owned()
    })
    .collect()
}

/// `model` as a message shows it: as written when it may be shown
/// ([`is_shown_model`]), else [`HIDDEN_MODEL`].
#[must_use]
pub fn shown(model: &str) -> &str {
    if is_shown_model(model) {
        model
    } else {
        HIDDEN_MODEL
    }
}
