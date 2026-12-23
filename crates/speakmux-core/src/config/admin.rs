//! The settings of the web page's admin: `[admin]`, `[store]` and
//! `[usage]`.

use std::path::PathBuf;

use toml::Spanned;

use super::ConfigErrorKind;
use super::error::Findings;
use super::raw::{RawAdmin, RawStore, RawUsage};

/// The default `path` of `[store]`.
const DEFAULT_STORE_PATH: &str = "speakmux.db";

/// The longest `path` of `[store]`, in characters.
pub const MAX_PATH_LENGTH: usize = 1024;

/// `[admin]`: who may use the web page's admin API.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdminConfig {
    /// Whether the admin API answers a request from another computer.
    /// Default `false`: only a request that a program on this computer sends
    /// to a loopback address, not through a proxy, is answered. With `true`
    /// the session cookie is sent over HTTPS only, so the gateway needs a
    /// proxy with HTTPS in front of it.
    pub allow_remote: bool,
}

impl AdminConfig {
    /// Every field of `[admin]` in the order of the declaration: its name as
    /// the file writes it, and its value as the file would write it.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self { allow_remote } = self;
        vec![("allow_remote", allow_remote.to_string())]
    }
}

/// `[store]`: the file that keeps the admin password and the sessions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreConfig {
    /// The SQLite file, as written. Default `speakmux.db`. A relative path
    /// starts at the folder of the configuration file, not at the current
    /// directory, so the gateway finds the same file wherever it is started
    /// from. 1 to [`MAX_PATH_LENGTH`] characters, none a control character.
    pub path: PathBuf,
}

impl Default for StoreConfig {
    fn default() -> Self {
        Self {
            path: PathBuf::from(DEFAULT_STORE_PATH),
        }
    }
}

impl StoreConfig {
    /// Every field of `[store]` in the order of the declaration: its name as
    /// the file writes it, and its value as the file would write it.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self { path } = self;
        vec![("path", format!("{:?}", path.display().to_string()))]
    }
}

/// The default `retention_days` of `[usage]`.
const DEFAULT_RETENTION_DAYS: u32 = 90;

/// The longest `retention_days` of `[usage]`: ten years.
pub const MAX_RETENTION_DAYS: u32 = 3_650;

/// The default `inr_per_usd` of `[usage]`: the Reserve Bank of India's
/// reference rate of 18 December 2026, 92.3659 rupees to the dollar, as
/// published at
/// <https://www.msei.in/markets/Currency/Historical-Data/RBIReferenceRateArchives.aspx>.
pub const DEFAULT_INR_PER_USD: f64 = 92.37;

/// The largest `inr_per_usd` of `[usage]`.
pub const MAX_INR_PER_USD: f64 = 10_000.0;

/// `[usage]`: the log of speech requests the web page's Activity and Usage
/// read. It holds no text, audio, key or header of a request.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageConfig {
    /// Whether speech requests are logged. Default `true`.
    pub enabled: bool,
    /// How many days a request is kept, from 1 to [`MAX_RETENTION_DAYS`].
    /// Default 90.
    pub retention_days: u32,
    /// The rupees to a dollar that a price in rupees is converted at, above
    /// 0 and at most [`MAX_INR_PER_USD`]. Default [`DEFAULT_INR_PER_USD`].
    pub inr_per_usd: f64,
}

impl Default for UsageConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_days: DEFAULT_RETENTION_DAYS,
            inr_per_usd: DEFAULT_INR_PER_USD,
        }
    }
}

impl UsageConfig {
    /// Every field of `[usage]` in the order of the declaration: its name as
    /// the file writes it, and its value as the file would write it.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self {
            enabled,
            retention_days,
            inr_per_usd,
        } = self;
        vec![
            ("enabled", enabled.to_string()),
            ("retention_days", retention_days.to_string()),
            ("inr_per_usd", inr_per_usd.to_string()),
        ]
    }
}

/// What `[usage]` sets. A `retention_days` or `inr_per_usd` that is refused
/// leaves the default in place, and a finding says why.
pub(super) fn usage(raw: &RawUsage, out: &mut Findings) -> UsageConfig {
    let defaults = UsageConfig::default();
    let retention_days = raw.retention_days.as_ref().and_then(|raw| {
        let value = raw
            .get_ref()
            .0
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| (1..=MAX_RETENTION_DAYS).contains(value));
        if value.is_none() {
            out.push(
                raw.span().start,
                ConfigErrorKind::OutOfRange,
                format!(
                    "`retention_days` of `[usage]` must be a whole number from 1 to \
                     {MAX_RETENTION_DAYS}"
                ),
            );
        }
        value
    });
    let inr_per_usd = raw.inr_per_usd.as_ref().and_then(|raw| {
        let value = *raw.get_ref();
        let fits = value.is_finite() && value > 0.0 && value <= MAX_INR_PER_USD;
        if !fits {
            out.push(
                raw.span().start,
                ConfigErrorKind::OutOfRange,
                format!(
                    "`inr_per_usd` of `[usage]` must be a number above 0 and at most \
                     {MAX_INR_PER_USD}"
                ),
            );
        }
        fits.then_some(value)
    });
    UsageConfig {
        enabled: raw.enabled.unwrap_or(defaults.enabled),
        retention_days: retention_days.unwrap_or(defaults.retention_days),
        inr_per_usd: inr_per_usd.unwrap_or(defaults.inr_per_usd),
    }
}

/// What `[admin]` sets.
pub(super) fn admin(raw: &RawAdmin) -> AdminConfig {
    AdminConfig {
        allow_remote: raw
            .allow_remote
            .unwrap_or(AdminConfig::default().allow_remote),
    }
}

/// What `[store]` sets. A `path` that is refused leaves the default in
/// place, and a finding says why.
pub(super) fn store(raw: &RawStore, out: &mut Findings) -> StoreConfig {
    let path = raw
        .path
        .as_ref()
        .and_then(|raw| path(raw, "path", "store", out));
    path.map_or_else(StoreConfig::default, |path| StoreConfig { path })
}

/// The path that `field` of `[section]` sets: 1 to [`MAX_PATH_LENGTH`]
/// characters, none a control character.
pub(super) fn path(
    raw: &Spanned<String>,
    field: &str,
    section: &str,
    out: &mut Findings,
) -> Option<PathBuf> {
    let text = raw.get_ref();
    let length = text.chars().count();
    if length == 0 || length > MAX_PATH_LENGTH || text.chars().any(char::is_control) {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidPath,
            format!(
                "`{field}` of `[{section}]` must be a file path of 1 to {MAX_PATH_LENGTH} characters \
                 without control characters"
            ),
        );
        return None;
    }
    Some(PathBuf::from(text))
}
