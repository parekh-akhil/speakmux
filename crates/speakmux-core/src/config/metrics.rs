//! `[metrics]`: the numbers whoever runs the gateway reads with tools of
//! their own, at `/metrics` or sent over OpenTelemetry. The reasons for the
//! rules are in decision record 0018.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::Duration;

use toml::Spanned;
use url::Url;

use super::error::Findings;
use super::names::quoted;
use super::providers::forbidden_parts;
use super::raw::{RawMetrics, RawOtlp, Whole};
use super::{Config, ConfigErrorKind, ProxyChoice, ProxyRoute, SecretRef, proxies};

/// The default `interval_seconds` of `[metrics.otlp]`.
const DEFAULT_INTERVAL_SECONDS: u32 = 60;

/// The shortest `interval_seconds` of `[metrics.otlp]`.
pub const MIN_INTERVAL_SECONDS: u32 = 5;

/// The longest `interval_seconds` of `[metrics.otlp]`: an hour.
pub const MAX_INTERVAL_SECONDS: u32 = 3_600;

/// The path a collector takes metrics at, added to `endpoint`.
const METRICS_PATH: &str = "v1/metrics";

/// `[metrics]`: numbers about the requests of the gateway, for the owner's
/// own monitoring. Nothing is counted, answered or sent while it is off.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetricsConfig {
    /// Whether the gateway counts, and answers `GET /metrics`. Default
    /// `false`.
    pub enabled: bool,
    /// The key that `GET /metrics` asks for, `env:NAME` or `secret:NAME`.
    /// `None`, the default, answers only programs on this computer.
    pub key: Option<SecretRef>,
    /// `[metrics.otlp]`: where the numbers are sent. `None`, the default,
    /// sends nothing.
    pub otlp: Option<OtlpConfig>,
}

/// `[metrics.otlp]`: an OpenTelemetry collector, or a service that takes what
/// one does, that the numbers are sent to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtlpConfig {
    /// Its address as the file writes it: `http://` or `https://`, a host
    /// and, when needed, a port and a path. It holds no user name, password,
    /// query or fragment.
    pub endpoint: Url,
    /// The headers each sending carries, by name in lower case, such as the
    /// key of a hosted service. Each value is a reference, never the value.
    pub headers: BTreeMap<String, SecretRef>,
    /// How often the numbers are sent, from [`MIN_INTERVAL_SECONDS`] to
    /// [`MAX_INTERVAL_SECONDS`]. Default 60.
    pub interval_seconds: u32,
    /// Whether a count is sent as its total or as what was added to it.
    pub temporality: Temporality,
    /// The proxy it is reached through, or `None` to go by `[network]`.
    pub proxy: Option<ProxyChoice>,
}

/// What a count that is sent stands for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Temporality {
    /// Its total since the gateway began to count.
    #[default]
    Cumulative,
    /// What was added since the last sending that arrived.
    Delta,
}

impl Temporality {
    /// Every one, in the order messages list them.
    pub const ALL: [Self; 2] = [Self::Cumulative, Self::Delta];

    /// The name the file writes it by.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Cumulative => "cumulative",
            Self::Delta => "delta",
        }
    }
}

impl fmt::Display for Temporality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl MetricsConfig {
    /// Every field of `[metrics]` in the order of the declaration: its name
    /// as the file writes it, and its value as the file would write it. The
    /// key and the fields of `[metrics.otlp]` are listed only when they are
    /// set; a key and a header are shown as their references.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self { enabled, key, otlp } = self;
        let mut fields = vec![("enabled", enabled.to_string())];
        if let Some(key) = key {
            fields.push(("key", format!("\"{key}\"")));
        }
        if let Some(OtlpConfig {
            endpoint,
            headers,
            interval_seconds,
            temporality,
            proxy,
        }) = otlp
        {
            fields.push(("otlp.endpoint", format!("\"{endpoint}\"")));
            let headers: Vec<String> = headers
                .iter()
                .map(|(name, value)| format!("\"{name}\" = \"{value}\""))
                .collect();
            if !headers.is_empty() {
                fields.push(("otlp.headers", format!("{{ {} }}", headers.join(", "))));
            }
            fields.push(("otlp.interval_seconds", interval_seconds.to_string()));
            fields.push(("otlp.temporality", format!("\"{temporality}\"")));
            if let Some(proxy) = proxy {
                fields.push(("otlp.proxy", format!("{:?}", proxy.name())));
            }
        }
        fields
    }

    /// The secrets that serving with the section on needs, each with the
    /// field it is of, in words. None while it is off.
    pub fn secrets(&self) -> impl Iterator<Item = (String, &SecretRef)> {
        let key = self
            .key
            .iter()
            .map(|key| ("`key` of `[metrics]`".to_owned(), key));
        let headers = self.otlp.iter().flat_map(|otlp| &otlp.headers);
        let headers =
            headers.map(|(name, value)| (format!("header `{name}` of `[metrics.otlp]`"), value));
        key.chain(headers).filter(|_| self.enabled)
    }
}

impl OtlpConfig {
    /// Where the metrics are sent: `/v1/metrics` below `endpoint`, or
    /// `endpoint` itself when it ends with that.
    #[must_use]
    pub fn address(&self) -> Url {
        let path = self.endpoint.path().trim_end_matches('/');
        let mut address = self.endpoint.clone();
        if !path.ends_with(METRICS_PATH) {
            address.set_path(&format!("{path}/{METRICS_PATH}"));
        }
        address
    }

    /// The time between two sendings.
    #[must_use]
    pub fn interval(&self) -> Duration {
        Duration::from_secs(u64::from(self.interval_seconds))
    }
}

impl Config {
    /// How the metrics leave for `otlp`: by its `proxy`, else as a call to
    /// its address does ([`route_to`](Self::route_to)).
    #[must_use]
    pub fn route_of_otlp<'a>(&'a self, otlp: &'a OtlpConfig) -> ProxyRoute<'a> {
        otlp.proxy
            .as_ref()
            .map_or_else(|| self.route_to(Some(&otlp.endpoint)), ProxyChoice::route)
    }
}

/// What `[metrics]` sets, with `proxies` the names of the proxies the file
/// has. A field that is refused is left out, and a finding says why.
pub(super) fn metrics(
    raw: &RawMetrics,
    proxies: &BTreeSet<&str>,
    out: &mut Findings,
) -> MetricsConfig {
    MetricsConfig {
        enabled: raw.enabled.unwrap_or_default(),
        key: raw
            .key
            .as_ref()
            .and_then(|raw| reference(raw, "`key` of `[metrics]`", out)),
        otlp: raw.otlp.as_ref().and_then(|raw| otlp(raw, proxies, out)),
    }
}

/// `[metrics.otlp]`, or `None` with findings when its address is missing or
/// refused.
fn otlp(raw: &Spanned<RawOtlp>, names: &BTreeSet<&str>, out: &mut Findings) -> Option<OtlpConfig> {
    let at = raw.span().start;
    let raw = raw.get_ref();
    let endpoint = match &raw.endpoint {
        Some(raw) => endpoint(raw, out),
        None => {
            out.push(
                at,
                ConfigErrorKind::MissingKey,
                "`[metrics.otlp]` needs an `endpoint`, such as `http://127.0.0.1:4318`".to_owned(),
            );
            None
        }
    };
    let mut headers = BTreeMap::new();
    for (name, value) in &raw.headers {
        let lower = name.get_ref().to_ascii_lowercase();
        if !is_header_name(&lower) {
            out.push(
                name.span().start,
                ConfigErrorKind::InvalidName,
                "a name in `headers` of `[metrics.otlp]` must be a header's: 1 to 64 letters, \
                 digits and `-`, and none that speakmux sets itself (`content-type`, \
                 `content-length`, `host`)"
                    .to_owned(),
            );
            continue;
        }
        let Some(value) = reference(value, "each value in `headers` of `[metrics.otlp]`", out)
        else {
            continue;
        };
        if headers.insert(lower, value).is_some() {
            out.push(
                name.span().start,
                ConfigErrorKind::Duplicate,
                "a header is written twice in `headers` of `[metrics.otlp]`; case does not count"
                    .to_owned(),
            );
        }
    }
    let interval_seconds = raw
        .interval_seconds
        .as_ref()
        .and_then(|raw| interval(raw, out))
        .unwrap_or(DEFAULT_INTERVAL_SECONDS);
    let temporality = raw
        .temporality
        .as_ref()
        .and_then(|raw| temporality(raw, out))
        .unwrap_or_default();
    let proxy = proxies::choice(raw.proxy.as_ref(), names, out);
    Some(OtlpConfig {
        endpoint: endpoint?,
        headers,
        interval_seconds,
        temporality,
        proxy,
    })
}

/// A reference to a secret in `field`. The finding does not repeat what is
/// written, because text that is not a reference may be a key.
fn reference(raw: &Spanned<String>, field: &str, out: &mut Findings) -> Option<SecretRef> {
    let found = SecretRef::parse(raw.get_ref());
    if found.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidSecretRef,
            format!(
                "{field} must be written `env:NAME` or `secret:NAME`; what is written here is not \
                 shown because it may be a secret"
            ),
        );
    }
    found
}

/// The address of a collector. No finding repeats what is written, because an
/// address can carry a key.
fn endpoint(raw: &Spanned<String>, out: &mut Findings) -> Option<Url> {
    let url = Url::parse(raw.get_ref())
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
        .filter(|url| forbidden_parts(url).is_empty());
    if url.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidUrl,
            "`endpoint` of `[metrics.otlp]` must be `http://` or `https://`, a host and, when \
             needed, a port and a path, without a user name, a password, a query or a fragment: \
             a key belongs in `headers`, as `env:NAME`; what is written here is not shown"
                .to_owned(),
        );
    }
    url
}

fn interval(raw: &Spanned<Whole>, out: &mut Findings) -> Option<u32> {
    let value = raw
        .get_ref()
        .0
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| (MIN_INTERVAL_SECONDS..=MAX_INTERVAL_SECONDS).contains(value));
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!(
                "`interval_seconds` of `[metrics.otlp]` must be a whole number from \
                 {MIN_INTERVAL_SECONDS} to {MAX_INTERVAL_SECONDS}"
            ),
        );
    }
    value
}

fn temporality(raw: &Spanned<String>, out: &mut Findings) -> Option<Temporality> {
    let found = Temporality::ALL
        .into_iter()
        .find(|temporality| temporality.name() == raw.get_ref());
    if found.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::UnknownTemporality,
            format!(
                "`temporality` of `[metrics.otlp]` must be one of {}",
                quoted(Temporality::ALL.map(Temporality::name))
            ),
        );
    }
    found
}

/// Whether `name`, in lower case, may be a header of the owner's.
fn is_header_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !["content-type", "content-length", "host"].contains(&name)
}
