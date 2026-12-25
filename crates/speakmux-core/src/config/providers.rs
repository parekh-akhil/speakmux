//! Checks of the `[providers.<name>]` tables.

use std::collections::BTreeSet;

use toml::Spanned;
use url::Url;

use super::error::Findings;
use super::local::{LOCAL_KIND, no_way_out};
use super::names::{MAX_MODEL_LENGTH, display_name, entry_name, is_model};
use super::proxies::{choice, key_proxies};
use super::raw::RawProvider;
use super::values::{DOUBLE_SHARE, no_duplicates, quoted, strategy};
use super::{ChainKind, ConfigErrorKind, Passthrough, ProviderEntry, SecretRef};

/// Checks one provider entry, with `proxies` the names of the proxies the
/// file has.
pub(super) fn provider(
    name: &Spanned<String>,
    raw: &RawProvider,
    proxies: &BTreeSet<&str>,
    out: &mut Findings,
) -> ProviderEntry {
    entry_name(name, "a provider name", out);
    if let Some(kind) = &raw.kind {
        entry_name(kind, "`kind` of a provider", out);
    }
    let kind = raw.kind.as_ref().unwrap_or(name).get_ref().clone();
    let credentials = if kind == LOCAL_KIND {
        no_way_out(raw, out);
        Vec::new()
    } else {
        credentials(name, raw, out)
    };
    ProviderEntry {
        kind,
        base_url: raw.base_url.as_ref().and_then(|raw| base_url(raw, out)),
        key_proxies: key_proxies(raw, &credentials, proxies, out),
        credentials,
        proxy: choice(raw.proxy.as_ref(), proxies, out),
        strategy: strategy(raw.strategy.as_ref(), out),
        stt_models: models(raw, ChainKind::Stt, out),
        tts_models: models(raw, ChainKind::Tts, out),
        display_name: display_name(raw.display_name.as_ref(), out),
        passthrough: passthrough(raw.passthrough.as_ref(), out),
    }
}

/// A `passthrough`; `off` when it is not written, or not one of the three.
fn passthrough(raw: Option<&Spanned<String>>, out: &mut Findings) -> Passthrough {
    let Some(raw) = raw else {
        return Passthrough::Off;
    };
    Passthrough::of(raw.get_ref()).unwrap_or_else(|| {
        out.push(
            raw.span().start,
            ConfigErrorKind::UnknownPassthrough,
            format!(
                "`passthrough` must be one of {}",
                quoted(Passthrough::ALL_VALUES.map(Passthrough::name))
            ),
        );
        Passthrough::Off
    })
}

/// The models an entry lists for the side `kind`, when it writes the list:
/// each follows the rule for models, none twice. No finding repeats what is
/// written, because it may be a secret.
fn models(raw: &RawProvider, kind: ChainKind, out: &mut Findings) -> Option<Vec<String>> {
    let list = format!("`{kind}_models`");
    let found: Vec<(usize, String)> = raw
        .models(kind)?
        .iter()
        .filter_map(|raw| {
            if is_model(raw.get_ref()) {
                return Some((raw.span().start, raw.get_ref().clone()));
            }
            out.push(
                raw.span().start,
                ConfigErrorKind::InvalidModel,
                format!(
                    "each entry of {list} must be a model of 1 to {MAX_MODEL_LENGTH} \
                     characters without whitespace, control characters, invisible format \
                     characters or an empty part between two `/`; what is written here is not \
                     shown"
                ),
            );
            None
        })
        .collect();
    no_duplicates(&found, &list, "each model is listed once", out);
    Some(found.into_iter().map(|(_, model)| model).collect())
}

/// The credentials of a provider: at least one, each a reference, none twice.
fn credentials(name: &Spanned<String>, raw: &RawProvider, out: &mut Findings) -> Vec<SecretRef> {
    let written = raw.credentials.as_ref();
    if written.is_none_or(|credentials| credentials.get_ref().is_empty()) {
        out.push(
            written.map_or(name.span().start, |credentials| credentials.span().start),
            ConfigErrorKind::NoCredentials,
            "a provider needs `credentials` with at least one `env:NAME` or `secret:NAME`"
                .to_owned(),
        );
    }
    let found: Vec<(usize, SecretRef)> = written
        .map(|credentials| credentials.get_ref().as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|raw| Some((raw.span().start, reference(raw, "`credentials`", out)?)))
        .collect();
    no_duplicates(&found, "`credentials`", DOUBLE_SHARE, out);
    found.into_iter().map(|(_, reference)| reference).collect()
}

/// A reference to a secret, an entry of the list `list`, for example
/// `` `credentials` ``. The finding does not repeat what is written, because
/// text that is not a reference may be a key.
pub(super) fn reference(
    raw: &Spanned<String>,
    list: &str,
    out: &mut Findings,
) -> Option<SecretRef> {
    let reference = SecretRef::parse(raw.get_ref());
    if reference.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidSecretRef,
            format!(
                "each entry of {list} must be written `env:NAME`, where NAME is an environment \
                 variable, or `secret:NAME`, where NAME is a key of the secrets file (letters, \
                 digits and `_`, not starting with a digit); what is written here is not shown \
                 because it may be a secret"
            ),
        );
    }
    reference
}

/// A base URL. No finding repeats what is written, because a URL can carry a
/// password or a key.
fn base_url(raw: &Spanned<String>, out: &mut Findings) -> Option<Url> {
    let url = Url::parse(raw.get_ref())
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host());
    let Some(url) = url else {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidUrl,
            "`base_url` must be an absolute URL that starts with `http://` or `https://` and \
             names a host; what is written here is not shown"
                .to_owned(),
        );
        return None;
    };
    let forbidden = forbidden_parts(&url);
    if forbidden.is_empty() {
        return Some(url);
    }
    out.push(
        raw.span().start,
        ConfigErrorKind::InvalidUrl,
        format!(
            "`base_url` must not hold {}: a secret belongs in `credentials`, as `env:NAME`. A \
             base URL is `http://` or `https://`, a host and, when needed, a port and a path; \
             what is written here is not shown because it may hold a secret",
            forbidden.join(", ")
        ),
    );
    None
}

/// The parts of `url` that a base URL must not have, in words.
pub(super) fn forbidden_parts(url: &Url) -> Vec<&'static str> {
    [
        (!url.username().is_empty(), "a user name"),
        (url.password().is_some(), "a password"),
        (url.query().is_some(), "a query"),
        (url.fragment().is_some(), "a fragment"),
    ]
    .into_iter()
    .filter_map(|(present, part)| present.then_some(part))
    .collect()
}
