//! Reading a configuration file.

use std::collections::BTreeSet;
use std::ops::Range;

use serde::Deserialize;
use toml::Spanned;
use toml::de::{DeTable, Deserializer};
use url::Url;

use super::chains::{self, Context};
use super::error::Findings;
use super::raw::{RawConfig, RawProvider};
use super::values::{entry_name, strategy};
use super::{
    Config, ConfigError, ConfigErrorKind, ConfigErrors, Effective, FallbackConfig, HealthConfig,
    LatencyConfig, Position, ProviderEntry, RetryConfig, SecretRef, sections,
};

/// Reads the text of a configuration file. `file_name` is only used to say
/// where an error is; nothing is read from disk and no secret is resolved.
///
/// # Errors
///
/// Returns every problem of the file, in file order, each with its line and
/// column and a message that says what is allowed. Nothing is ignored: a key
/// the configuration does not have, a value of the wrong type or out of
/// range, a missing key, a target that names a provider the file does not
/// configure and a credential that is not written `env:NAME` are all errors.
///
/// Three kinds of problem end the reading where they are found, so they come
/// alone: text that is not valid TOML ([`ConfigErrorKind::Syntax`]), an
/// unknown key ([`ConfigErrorKind::UnknownKey`]) and a value of the wrong type
/// ([`ConfigErrorKind::WrongType`]).
pub fn load(text: &str, file_name: &str) -> Result<Config, ConfigErrors> {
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
        // The text is valid TOML here, so what is left is a key no table has
        // or a value of the wrong type. `serde` words the first one this way.
        if error.message().starts_with("unknown field") {
            let message = error.message().replacen("field", "key", 1);
            (ConfigErrorKind::UnknownKey, error.span(), message)
        } else {
            let message = wrong_type(error.message());
            (ConfigErrorKind::WrongType, error.span(), message)
        }
    })
}

/// The message for a value of the wrong type. `serde` writes `invalid type:
/// <the value>, expected <a type>`; only the type is kept, in the words of a
/// TOML file, because the value may be a secret written in the wrong place.
fn wrong_type(message: &str) -> String {
    let expected = match message.rsplit_once(", expected ") {
        Some((_, "i64")) => "a whole number",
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
    let context = Context {
        providers: &names,
        gateway: &gateway,
    };
    Config {
        providers: raw
            .providers
            .iter()
            .map(|(name, raw)| (name.get_ref().clone(), provider(name, raw, out)))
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
    }
}

fn provider(name: &Spanned<String>, raw: &RawProvider, out: &mut Findings) -> ProviderEntry {
    entry_name(name, "provider", out);
    let written = raw.credentials.as_ref();
    if written.is_none_or(|credentials| credentials.get_ref().is_empty()) {
        out.push(
            written.map_or(name.span().start, |credentials| credentials.span().start),
            ConfigErrorKind::NoCredentials,
            "a provider needs `credentials` with at least one `env:NAME`".to_owned(),
        );
    }
    ProviderEntry {
        kind: raw
            .kind
            .as_ref()
            .map_or_else(|| name.get_ref().clone(), |kind| kind.get_ref().clone()),
        base_url: raw.base_url.as_ref().and_then(|raw| base_url(raw, out)),
        credentials: written
            .map(|credentials| credentials.get_ref().as_slice())
            .unwrap_or_default()
            .iter()
            .filter_map(|raw| credential(raw, out))
            .collect(),
        strategy: strategy(raw.strategy.as_ref(), out),
    }
}

/// A credential reference. The finding does not repeat what is written,
/// because text that is not a reference may be a key.
fn credential(raw: &Spanned<String>, out: &mut Findings) -> Option<SecretRef> {
    let reference = SecretRef::parse(raw.get_ref());
    if reference.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidSecretRef,
            "each entry of `credentials` must be written `env:NAME`, where NAME is an \
             environment variable (letters, digits and `_`, not starting with a digit); what \
             is written here is not shown because it may be a secret"
                .to_owned(),
        );
    }
    reference
}

/// A base URL. The finding does not repeat what is written, because a URL can
/// carry a password.
fn base_url(raw: &Spanned<String>, out: &mut Findings) -> Option<Url> {
    let url = Url::parse(raw.get_ref())
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"));
    if url.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidUrl,
            "`base_url` must be an absolute URL that starts with `http://` or `https://`"
                .to_owned(),
        );
    }
    url
}
