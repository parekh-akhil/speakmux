//! Reading a configuration file.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use serde::Deserialize;
use toml::Spanned;
use toml::de::{DeTable, Deserializer};

use super::admin;
use super::agents;
use super::chain_languages;
use super::chains::{self, Context};
use super::error::Findings;
use super::gateway;
use super::language_check::language;
use super::local;
use super::metrics;
use super::names::is_shown_name;
use super::prices;
use super::providers::provider;
use super::proxies;
use super::raw::{RawConfig, RawStep};
use super::telemetry;
use super::voices_check::voices;
use super::{
    ChainKind, Config, ConfigError, ConfigErrorKind, ConfigErrors, Effective, FallbackConfig,
    HealthConfig, LatencyConfig, Position, RetryConfig, sections,
};

/// The mark a file may start with to say it is UTF-8.
const BYTE_ORDER_MARK: char = '\u{feff}';

/// What `serde` says before the name of a key no table has.
const UNKNOWN_FIELD: &str = "unknown field `";

/// What the TOML reader says of a whole number that fits no integer type.
const OVERFLOWED: &str = "integer number overflowed";

/// Reads the text of a configuration file. `file_name` is only used to say
/// where an error is; nothing is read from disk and no secret is resolved.
///
/// A byte-order mark at the start of the text is skipped and is not counted
/// in a column.
///
/// # Errors
///
/// Returns every problem of the file, in file order, each with its line and
/// column and a message that says what is allowed. Nothing is ignored: a key
/// the configuration does not have, a value of the wrong type or out of
/// range, a missing key, a target that names a provider the file does not
/// configure, a credential or a gateway key that is not written `env:NAME`,
/// and authentication off while `listen` is not a loopback address are all
/// errors. Whether a gateway key is listed and set is not checked here: a
/// file without one loads, and [`Config::serving_problems`] says whether it
/// can be served.
/// A message does not repeat a value or a name that may be a secret.
///
/// Three kinds of problem end the reading where they are found, so they come
/// alone: text that is not valid TOML ([`ConfigErrorKind::Syntax`]), an
/// unknown key ([`ConfigErrorKind::UnknownKey`]) and a value of the wrong type
/// ([`ConfigErrorKind::WrongType`]).
pub fn load(text: &str, file_name: &str) -> Result<Config, ConfigErrors> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let raw = read(text).map_err(|(kind, span, message)| {
        ConfigErrors::new(vec![ConfigError {
            file: Some(file_name.to_owned()),
            position: span.map(|span| Position::at(text, span.start)),
            kind,
            message,
        }])
    })?;
    let mut findings = Findings::default();
    let config = check(&raw, &mut findings);
    match findings.into_errors(text, file_name) {
        Some(errors) => Err(errors),
        None => Ok(config),
    }
}

/// Where the name of each provider entry is written in the text of a
/// configuration file, by the name of the entry. A check that [`load`] does
/// not make, such as whether an adapter exists for the `kind` of an entry,
/// uses it to say where the entry is.
///
/// A byte-order mark is skipped as in [`load`]. Text that [`load`] cannot
/// read at all (it is not valid TOML, or it has an unknown key or a value of
/// the wrong type) gives no position.
#[must_use]
pub fn provider_positions(text: &str) -> BTreeMap<String, Position> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let providers = read(text).map(|raw| raw.providers).unwrap_or_default();
    let place = |name: &Spanned<String>| Position::at(text, name.span().start);
    providers
        .keys()
        .map(|name| (name.get_ref().clone(), place(name)))
        .collect()
}

/// Where each model of the list of side `kind` (`stt_models` or
/// `tts_models`) of each provider entry is written in the text of a
/// configuration file: by the name of the entry, at the place of the model
/// in [`ProviderEntry::models`](super::ProviderEntry::models). An entry
/// that writes no such list has an empty one. A position is that of the
/// quote that opens the model. A check that [`load`] does not make, such as
/// whether the manifest of the entry's kind lists a model, uses it to say
/// where the model is.
///
/// A byte-order mark is skipped as in [`load`]. Text that [`load`] cannot
/// read at all gives no position.
#[must_use]
pub fn model_positions(text: &str, kind: ChainKind) -> BTreeMap<String, Vec<Position>> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let providers = read(text).map(|raw| raw.providers).unwrap_or_default();
    let place = |model: &Spanned<String>| Position::at(text, model.span().start);
    providers
        .iter()
        .map(|(name, raw)| {
            let listed = raw.models(kind).unwrap_or_default();
            (name.get_ref().clone(), listed.iter().map(place).collect())
        })
        .collect()
}

/// Where each credential of each provider entry is written in `text`: by
/// the name of the entry, at the place of the credential in its list.
/// Text that [`load`] cannot read at all gives no position.
pub(super) fn credential_places(text: &str) -> BTreeMap<String, Vec<Position>> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let providers = read(text).map(|raw| raw.providers).unwrap_or_default();
    let place = |credential: &Spanned<String>| Position::at(text, credential.span().start);
    providers
        .iter()
        .map(|(name, raw)| {
            let written = raw
                .credentials
                .as_ref()
                .map(|list| list.get_ref().as_slice());
            let places = written.unwrap_or_default().iter().map(place).collect();
            (name.get_ref().clone(), places)
        })
        .collect()
}

/// Where each target of each chain is written in the text of a
/// configuration file: by the name of the chain, then the place of the step
/// among the chain's steps, then the place of the target in the step's
/// `targets`, both counted from 0. A position is that of the quote that
/// opens the target.
///
/// For a text that [`load`] accepts, the places are those of
/// [`ChainConfig::steps`](super::ChainConfig::steps) and
/// [`StepConfig::targets`](super::StepConfig::targets), so a check that
/// [`load`] does not make, such as whether the provider of a target can do
/// what its chain is for, can say where the target is.
///
/// A byte-order mark is skipped as in [`load`]. Text that [`load`] cannot
/// read at all gives no position.
#[must_use]
pub fn target_positions(text: &str) -> BTreeMap<String, Vec<Vec<Position>>> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let chains = read(text).map(|raw| raw.chains).unwrap_or_default();
    let place = |target: &Spanned<String>| Position::at(text, target.span().start);
    let step = |step: &Spanned<RawStep>| {
        let targets = step.get_ref().targets.as_ref();
        let written = targets.map(|targets| targets.get_ref().as_slice());
        written.unwrap_or_default().iter().map(place).collect()
    };
    chains
        .iter()
        .map(|(name, chain)| {
            (
                name.get_ref().clone(),
                chain.steps.iter().map(step).collect(),
            )
        })
        .collect()
}

/// Where `[server.auth]` says what it says of the gateway keys in the text
/// of a configuration file. See [`auth_places`].
#[derive(Debug, Default)]
pub(super) struct AuthPlaces {
    /// The place that says most about a missing key: the `keys` list, else
    /// the `enabled` switch, else the `[server.auth]` table, else none.
    pub(super) missing: Option<Position>,
    /// The place of each key in `keys`, in the order of the list.
    pub(super) keys: Vec<Position>,
}

/// Where `[server.auth]`, its switch and its keys are written in `text`.
/// Text that [`load`] cannot read at all gives no position.
pub(super) fn auth_places(text: &str) -> AuthPlaces {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let Some(table) = read(text).ok().and_then(|raw| raw.server.auth) else {
        return AuthPlaces::default();
    };
    let place = |offset: usize| Position::at(text, offset);
    let auth = table.get_ref();
    let missing = auth
        .keys
        .as_ref()
        .map(|keys| keys.span().start)
        .or(auth.enabled.as_ref().map(|switch| switch.span().start))
        .unwrap_or(table.span().start);
    let keys = auth.keys.as_ref().map(|keys| keys.get_ref().as_slice());
    AuthPlaces {
        missing: Some(place(missing)),
        keys: keys
            .unwrap_or_default()
            .iter()
            .map(|key| place(key.span().start))
            .collect(),
    }
}

/// A problem that ends the reading: its kind, where it is, and a message.
type Stop = (ConfigErrorKind, Option<Range<usize>>, String);

/// Parses the text, then fits it to the tables and keys of the configuration.
fn read(text: &str) -> Result<RawConfig, Stop> {
    let table = DeTable::parse(text).map_err(|error| {
        (
            ConfigErrorKind::Syntax,
            error.span(),
            error.message().to_owned(),
        )
    })?;
    RawConfig::deserialize(Deserializer::from(table)).map_err(|error| {
        let (kind, message) = stop(error.message());
        (kind, error.span(), message)
    })
}

/// The kind and the message for what stopped the fitting. The text is valid
/// TOML there, so it is a key no table has, a whole number too large to read,
/// or a value of the wrong type. The first two are known by the words `serde`
/// and the TOML reader use; tests hold both to those words.
fn stop(message: &str) -> (ConfigErrorKind, String) {
    if message.starts_with(UNKNOWN_FIELD) {
        (ConfigErrorKind::UnknownKey, unknown_key(message))
    } else if message == OVERFLOWED {
        (
            ConfigErrorKind::OutOfRange,
            "a whole number too large for any field".to_owned(),
        )
    } else {
        (ConfigErrorKind::WrongType, wrong_type(message))
    }
}

/// The message for a key no table has. `serde` writes ``unknown field `<the
/// key>`, expected <the keys of the table>``. The list is kept. The key is
/// kept only when it is an ordinary, short name, because anything else may
/// be a secret pasted where a key belongs.
fn unknown_key(message: &str) -> String {
    // The list holds only the keys of this schema, so the last `expected` is
    // the one `serde` wrote, whatever the key itself contains.
    let parts = message
        .strip_prefix(UNKNOWN_FIELD)
        .and_then(|rest| rest.rsplit_once("`, expected "));
    match parts {
        Some((key, allowed)) if is_shown_name(key) => {
            format!("unknown key `{key}`; expected {allowed}")
        }
        Some((_, allowed)) => format!(
            "unknown key, whose name is not shown because it may be a secret; expected {allowed}"
        ),
        None => "a key that this table of the configuration does not have".to_owned(),
    }
}

/// The message for a value of the wrong type. `serde` writes `invalid type:
/// <the value>, expected <a type>`; only the type is kept, in the words of a
/// TOML file, because the value may be a secret written in the wrong place.
fn wrong_type(message: &str) -> String {
    let expected = match message.rsplit_once(", expected ") {
        Some((_, "f64")) => "a number",
        Some((_, "a sequence")) => "a list",
        Some((_, "a map")) => "a table",
        Some((_, expected)) if expected.starts_with("struct ") => "a table",
        Some((_, expected)) => expected,
        None => return "a value of the wrong type".to_owned(),
    };
    format!("a value of the wrong type; expected {expected}")
}

/// Checks every value. The result is complete when `out` stays empty.
fn check(raw: &RawConfig, out: &mut Findings) -> Config {
    let retry = RetryConfig::default();
    let health = HealthConfig::default();
    let gateway = Effective {
        retry: retry.with(&sections::retry(&raw.retry, &retry, out)),
        fallback: FallbackConfig::default().with(&sections::fallback(&raw.fallback)),
        health: health.with(&sections::health(&raw.health, &health, out)),
        latency: LatencyConfig::default().with(&sections::latency(&raw.latency, out)),
    };
    let names: BTreeSet<&str> = raw
        .providers
        .keys()
        .map(|name| name.get_ref().as_str())
        .collect();
    let proxy_names: BTreeSet<&str> = raw
        .proxies
        .keys()
        .map(|name| name.get_ref().as_str())
        .collect();
    let facts = chain_languages::facts(&raw.chains);
    let context = Context {
        providers: &names,
        gateway: &gateway,
        chains: &facts,
    };
    Config {
        providers: raw
            .providers
            .iter()
            .map(|(name, raw)| {
                (
                    name.get_ref().clone(),
                    provider(name, raw, &proxy_names, out),
                )
            })
            .collect(),
        chains: raw
            .chains
            .iter()
            .filter_map(|(name, raw)| {
                let chain = chains::chain(name, raw, &context, out)?;
                Some((name.get_ref().clone(), chain))
            })
            .collect(),
        retry: gateway.retry,
        fallback: gateway.fallback,
        health: gateway.health,
        latency: gateway.latency,
        server: gateway::server(&raw.server, out),
        chunking: gateway::chunking(&raw.chunking, out),
        streaming: gateway::streaming(&raw.streaming, out),
        admin: admin::admin(&raw.admin),
        store: admin::store(&raw.store, out),
        usage: admin::usage(&raw.usage, out),
        local: local::local(&raw.local, out),
        voices: voices(&raw.voices, &names, out),
        language: language(&raw.language, out),
        prices: prices::prices(&raw.prices, &names, out),
        billing: prices::billing(&raw.billing, &proxy_names, out),
        proxies: proxies::proxies(&raw.proxies, out),
        network: proxies::network(&raw.network, &proxy_names, out),
        metrics: metrics::metrics(&raw.metrics, &proxy_names, out),
        telemetry: telemetry::telemetry(&raw.telemetry),
        agents: agents::agents(
            &raw.agents,
            &agents::Around {
                providers: &names,
                proxies: &proxy_names,
                facts: &facts,
                chains: &raw.chains,
            },
            out,
        ),
    }
}
