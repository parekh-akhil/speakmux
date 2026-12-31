//! The outbound proxies: `[proxies.<name>]`, `[network]`, and which proxy the
//! calls of a provider entry's key go through (`proxy` and `key_proxies` of
//! an entry). The rules are in decision record 0017.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::net::IpAddr;

use toml::Spanned;
use url::{Host, Url};

use super::error::Findings;
use super::names::{entry_name, shown};
use super::providers::forbidden_parts;
use super::raw::{RawNetwork, RawProvider, RawProxy};
use super::{Config, ConfigErrorKind, ProviderEntry, SecretRef};

/// What a `proxy` field writes for no proxy at all. No proxy may have this
/// name.
pub const DIRECT: &str = "direct";

/// The variables that name a proxy of the environment, which calls go
/// through by [`ProxyRoute::Environment`].
pub const PROXY_VARIABLES: [&str; 6] = [
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
];

/// The most bytes the `username` of a proxy may have, as UTF-8: what the
/// user names of SOCKS5 (RFC 1929) have room for.
pub const MAX_USERNAME_LENGTH: usize = 255;

/// One `[proxies.<name>]` table: a proxy that calls to providers may go
/// through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyConfig {
    /// Where the proxy is: `http://`, `https://` or `socks5://`, a host and,
    /// when it is not the usual one, a port. It never holds a user name, a
    /// password, a path, a query or a fragment.
    pub url: Url,
    /// The user name the proxy asks for, when it asks for one.
    pub username: Option<ProxyUser>,
    /// Where the password is, `env:NAME` or `secret:NAME`. Only a proxy with
    /// a [`username`](Self::username) may have one.
    pub password: Option<SecretRef>,
}

impl ProxyConfig {
    /// The references the proxy needs, the user name's before the
    /// password's.
    pub fn secrets(&self) -> impl Iterator<Item = &SecretRef> {
        let username = match &self.username {
            Some(ProxyUser::Secret(reference)) => Some(reference),
            Some(ProxyUser::Plain(_)) | None => None,
        };
        username.into_iter().chain(&self.password)
    }

    /// Whether what is sent to the proxy itself, its password included,
    /// crosses a network unencrypted: the proxy is not `https://` and not on
    /// this computer.
    #[must_use]
    pub fn is_unencrypted(&self) -> bool {
        self.url.scheme() != "https" && !is_this_computer(&self.url)
    }
}

/// The user name of a proxy. Its `Debug` output does not show one that is
/// written in the file, because some proxy services put a customer's number
/// or a token in it.
#[derive(Clone, PartialEq, Eq)]
pub enum ProxyUser {
    /// Written in the file.
    Plain(String),
    /// Kept where passwords are, `env:NAME` or `secret:NAME`.
    Secret(SecretRef),
}

impl fmt::Debug for ProxyUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plain(_) => f.write_str("Plain(..)"),
            Self::Secret(reference) => write!(f, "Secret({reference})"),
        }
    }
}

/// What a `proxy` field says.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProxyChoice {
    /// `"direct"`: no proxy, whatever the environment says.
    Direct,
    /// The name of a `[proxies.<name>]` table.
    Named(String),
}

impl ProxyChoice {
    /// The choice `text` writes.
    #[must_use]
    pub fn of(text: &str) -> Self {
        if text == DIRECT {
            Self::Direct
        } else {
            Self::Named(text.to_owned())
        }
    }

    /// The choice as the file writes it.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Direct => DIRECT,
            Self::Named(name) => name,
        }
    }

    /// The way a call leaves by this choice.
    #[must_use]
    pub fn route(&self) -> ProxyRoute<'_> {
        match self {
            Self::Direct => ProxyRoute::Direct,
            Self::Named(name) => ProxyRoute::Named(name),
        }
    }
}

/// How a call leaves the gateway.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProxyRoute<'a> {
    /// Nothing is said: through the proxy of the environment (`HTTPS_PROXY`,
    /// `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY`) when it names one, and
    /// directly otherwise.
    Environment,
    /// Directly.
    Direct,
    /// Through the proxy of this name.
    Named(&'a str),
}

/// `[network]`: what holds for every call that leaves the gateway.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkConfig {
    /// The proxy of every call that no provider entry, key or other table
    /// names a proxy for. Default none, which leaves it to the environment
    /// ([`ProxyRoute::Environment`]).
    pub proxy: Option<ProxyChoice>,
}

impl Config {
    /// How a call with the key `key` of the provider entry named `entry`
    /// leaves: by what `key_proxies` of the entry says for the key, else by
    /// the entry's `proxy`, else as a call to the entry's address does
    /// ([`route_to`](Self::route_to)). An entry the configuration does not
    /// have goes by `[network]`.
    #[must_use]
    pub fn route_of(&self, entry: &str, key: &SecretRef) -> ProxyRoute<'_> {
        match self.providers.get(entry) {
            Some(entry) => self.route_of_key(entry, key),
            None => self.route_to(None),
        }
    }

    fn route_of_key<'a>(&'a self, entry: &'a ProviderEntry, key: &SecretRef) -> ProxyRoute<'a> {
        entry
            .key_proxies
            .get(key)
            .or(entry.proxy.as_ref())
            .map_or_else(
                || self.route_to(entry.base_url.as_ref()),
                ProxyChoice::route,
            )
    }

    /// How a call to `address` that nothing else names a proxy for leaves:
    /// by the `proxy` of `[network]`, else by the environment. An address on
    /// this computer is never reached through a proxy that `[network]`
    /// names. `None` is an address on the internet, such as a provider's
    /// fixed one.
    #[must_use]
    pub fn route_to(&self, address: Option<&Url>) -> ProxyRoute<'_> {
        match &self.network.proxy {
            None => ProxyRoute::Environment,
            Some(_) if address.is_some_and(is_this_computer) => ProxyRoute::Direct,
            Some(choice) => choice.route(),
        }
    }

    /// How the reading of what OpenAI billed leaves: by the `proxy` of
    /// `[billing.openai]`, else by `[network]`.
    #[must_use]
    pub fn route_of_openai_billing(&self) -> ProxyRoute<'_> {
        let choice = self
            .billing
            .openai
            .as_ref()
            .and_then(|openai| openai.proxy.as_ref());
        choice.map_or_else(|| self.route_to(None), ProxyChoice::route)
    }

    /// Whether a call of the configuration may go through the proxy of the
    /// environment, when it names one.
    #[must_use]
    pub fn uses_environment_proxy(&self) -> bool {
        self.providers.values().any(|entry| {
            entry
                .credentials
                .iter()
                .any(|key| self.route_of_key(entry, key) == ProxyRoute::Environment)
        }) || self
            .agents
            .values()
            .any(|agent| self.route_of_llm(&agent.llm) == ProxyRoute::Environment)
    }

    /// Whether the key `key` of `entry` leaves another way than it did in
    /// `earlier`: through another proxy, or through one that changed.
    pub(super) fn leaves_otherwise(&self, earlier: &Self, entry: &str, key: &SecretRef) -> bool {
        let (before, now) = (earlier.route_of(entry, key), self.route_of(entry, key));
        let changed = |name: &str| earlier.proxies.get(name) != self.proxies.get(name);
        before != now || matches!(now, ProxyRoute::Named(name) if changed(name))
    }
}

/// Whether `url` names this computer: `localhost`, a name below it, or a
/// loopback address.
#[must_use]
pub fn is_this_computer(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            // The address of a `socks5://` URL is kept as it is written.
            let loopback = name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
            loopback || name == "localhost" || name.ends_with(".localhost")
        }
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => {
            address.is_loopback()
                || address
                    .to_ipv4_mapped()
                    .is_some_and(|address| address.is_loopback())
        }
        None => false,
    }
}

/// What `[proxies]` sets, by name. A proxy that is refused is left out, and
/// a finding says why.
pub(super) fn proxies(
    raw: &BTreeMap<Spanned<String>, Spanned<RawProxy>>,
    out: &mut Findings,
) -> BTreeMap<String, ProxyConfig> {
    raw.iter()
        .filter_map(|(name, raw)| Some((name.get_ref().clone(), proxy(name, raw, out)?)))
        .collect()
}

fn proxy(
    name: &Spanned<String>,
    raw: &Spanned<RawProxy>,
    out: &mut Findings,
) -> Option<ProxyConfig> {
    entry_name(name, "a proxy name", out);
    if name.get_ref() == DIRECT {
        out.push(
            name.span().start,
            ConfigErrorKind::InvalidName,
            "no proxy may be named `direct`: `proxy = \"direct\"` means no proxy".to_owned(),
        );
    }
    let raw = raw.get_ref();
    let url = match &raw.url {
        Some(url) => address(url, out),
        None => {
            out.push(
                name.span().start,
                ConfigErrorKind::MissingKey,
                "a proxy needs a `url`, such as `http://proxy.example:3128`".to_owned(),
            );
            None
        }
    };
    let username = raw.username.as_ref().and_then(|raw| username(raw, out));
    let password = raw.password.as_ref().and_then(|raw| password(raw, out));
    if let (None, Some(password)) = (&raw.username, &raw.password) {
        out.push(
            password.span().start,
            ConfigErrorKind::MissingKey,
            "a proxy with a `password` needs a `username`".to_owned(),
        );
    }
    Some(ProxyConfig {
        url: url?,
        username,
        password,
    })
}

/// The address of a proxy. No finding repeats what is written, because an
/// address can carry a password.
fn address(raw: &Spanned<String>, out: &mut Findings) -> Option<Url> {
    let url = Url::parse(raw.get_ref()).ok().filter(|url| {
        matches!(url.scheme(), "http" | "https" | "socks5")
            && url.host_str().is_some_and(|host| !host.is_empty())
    });
    let Some(url) = url else {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidUrl,
            "`url` of a proxy must start with `http://`, `https://` or `socks5://` and name a \
             host; what is written here is not shown"
                .to_owned(),
        );
        return None;
    };
    let mut forbidden = forbidden_parts(&url);
    if !matches!(url.path(), "" | "/") {
        forbidden.push("a path");
    }
    if forbidden.is_empty() {
        return Some(url);
    }
    out.push(
        raw.span().start,
        ConfigErrorKind::InvalidUrl,
        format!(
            "`url` of a proxy must not hold {}: a user name belongs in `username`, and a password \
             in `password`, as `secret:NAME` or `env:NAME`; what is written here is not shown \
             because it may hold a secret",
            forbidden.join(", ")
        ),
    );
    None
}

/// The user name of a proxy: a reference when it is written as one, and the
/// name itself otherwise. The finding does not repeat it.
fn username(raw: &Spanned<String>, out: &mut Findings) -> Option<ProxyUser> {
    let text = raw.get_ref();
    if let Some(reference) = SecretRef::parse(text) {
        return Some(ProxyUser::Secret(reference));
    }
    let refused = |character: char| character.is_control() || character == ':';
    if (1..=MAX_USERNAME_LENGTH).contains(&text.len()) && !text.chars().any(refused) {
        return Some(ProxyUser::Plain(text.clone()));
    }
    out.push(
        raw.span().start,
        ConfigErrorKind::InvalidUsername,
        format!(
            "`username` of a proxy must have 1 to {MAX_USERNAME_LENGTH} bytes, without `:` and \
             without control characters, or be written `env:NAME` or `secret:NAME`; what is \
             written here is not shown"
        ),
    );
    None
}

fn password(raw: &Spanned<String>, out: &mut Findings) -> Option<SecretRef> {
    let reference = SecretRef::parse(raw.get_ref());
    if reference.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidSecretRef,
            "`password` of a proxy must be written `env:NAME`, where NAME is an environment \
             variable, or `secret:NAME`, where NAME is a key of the secrets file; what is \
             written here is not shown because it may be a secret"
                .to_owned(),
        );
    }
    reference
}

/// What `[network]` sets, with `proxies` the names of the proxies the file
/// has.
pub(super) fn network(
    raw: &RawNetwork,
    proxies: &BTreeSet<&str>,
    out: &mut Findings,
) -> NetworkConfig {
    NetworkConfig {
        proxy: choice(raw.proxy.as_ref(), proxies, out),
    }
}

/// What a `proxy` field says, with `proxies` the names of the proxies the
/// file has. A name it does not have is a finding.
pub(super) fn choice(
    raw: Option<&Spanned<String>>,
    proxies: &BTreeSet<&str>,
    out: &mut Findings,
) -> Option<ProxyChoice> {
    let raw = raw?;
    let written = raw.get_ref();
    if written == DIRECT || proxies.contains(written.as_str()) {
        return Some(ProxyChoice::of(written));
    }
    let which = shown(written).map_or_else(
        || "a proxy whose name is not shown because it may be a secret".to_owned(),
        |name| format!("the proxy {name}"),
    );
    out.push(
        raw.span().start,
        ConfigErrorKind::UnknownProxy,
        format!(
            "`proxy` names {which}, and the file has no such `[proxies.<name>]`; write the name \
             of one, or `\"direct\"` for no proxy"
        ),
    );
    None
}

/// What `key_proxies` of a provider entry says: for a key of the entry, one
/// of `credentials`, the proxy its calls go through.
pub(super) fn key_proxies(
    raw: &RawProvider,
    credentials: &[SecretRef],
    proxies: &BTreeSet<&str>,
    out: &mut Findings,
) -> BTreeMap<SecretRef, ProxyChoice> {
    raw.key_proxies
        .iter()
        .filter_map(|(key, proxy)| {
            let reference = SecretRef::parse(key.get_ref());
            let listed = reference.filter(|reference| credentials.contains(reference));
            if listed.is_none() {
                out.push(
                    key.span().start,
                    ConfigErrorKind::UnknownCredential,
                    "each name in `key_proxies` must be one of the entry's `credentials`, written \
                     the same way (`env:NAME` or `secret:NAME`); what is written here is not \
                     shown because it may be a secret"
                        .to_owned(),
                );
            }
            Some((listed?, choice(Some(proxy), proxies, out)?))
        })
        .collect()
}
