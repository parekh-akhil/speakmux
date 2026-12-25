//! `[local]`: the speech models on this computer.

use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::time::Duration;

use toml::Spanned;

use super::admin;
use super::error::Findings;
use super::raw::{RawLocal, RawProvider, Whole};
use super::{ConfigErrorKind, ProviderEntry};

/// The `kind` of the provider entry whose models run on this computer. Such an
/// entry has no key and no address: nothing leaves the computer.
pub const LOCAL_KIND: &str = "local";

/// The default `models_dir`.
const DEFAULT_MODELS_DIR: &str = "models";

/// The most threads that `threads = 0` stands for: above it the measured models gained little,
/// and the rest of the computer would wait.
const MOST_CHOSEN_THREADS: u16 = 4;

/// The default `keep_loaded_minutes`.
const DEFAULT_KEEP_LOADED_MINUTES: u16 = 10;

/// What `threads` may be.
const THREADS: RangeInclusive<u16> = 0..=256;

/// What `keep_loaded_minutes` may be, at most a day.
const KEEP_LOADED_MINUTES: RangeInclusive<u16> = 0..=1440;

/// `[local]`: the speech models on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalConfig {
    /// The folder of the models, as written. Default `models`. A relative path
    /// starts at the folder of the configuration file. 1 to
    /// [`MAX_PATH_LENGTH`](super::MAX_PATH_LENGTH) characters, none a control
    /// character. It is made with the first download.
    pub models_dir: PathBuf,
    /// The threads a model runs on, 0 to 256. The default, 0, lets speakmux
    /// choose ([`threads_used`](Self::threads_used)).
    pub threads: u16,
    /// How long a model stays in memory after its last request, 0 to 1440
    /// minutes. Default 10.
    pub keep_loaded_minutes: u16,
}

impl Default for LocalConfig {
    fn default() -> Self {
        Self {
            models_dir: PathBuf::from(DEFAULT_MODELS_DIR),
            threads: 0,
            keep_loaded_minutes: DEFAULT_KEEP_LOADED_MINUTES,
        }
    }
}

impl LocalConfig {
    /// Every field of `[local]` in the order of the declaration: its name as
    /// the file writes it, and its value as the file would write it.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self {
            models_dir,
            threads,
            keep_loaded_minutes,
        } = self;
        vec![
            (
                "models_dir",
                format!("{:?}", models_dir.display().to_string()),
            ),
            ("threads", threads.to_string()),
            ("keep_loaded_minutes", keep_loaded_minutes.to_string()),
        ]
    }

    /// The threads a model runs on: `threads`, or half of what the computer
    /// runs at the same time, at least 1 and at most 4, when that is 0.
    #[must_use]
    pub fn threads_used(&self) -> u16 {
        if self.threads > 0 {
            return self.threads;
        }
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        u16::try_from(cores / 2)
            .unwrap_or(MOST_CHOSEN_THREADS)
            .clamp(1, MOST_CHOSEN_THREADS)
    }

    /// `keep_loaded_minutes` as a duration.
    #[must_use]
    pub fn keep_loaded(&self) -> Duration {
        Duration::from_secs(u64::from(self.keep_loaded_minutes) * 60)
    }
}

impl ProviderEntry {
    /// Whether the models of the entry run on this computer, so that it has no
    /// key.
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.kind == LOCAL_KIND
    }
}

/// What `[local]` sets. A value that is refused leaves the default in place,
/// and a finding says why.
pub(super) fn local(raw: &RawLocal, out: &mut Findings) -> LocalConfig {
    let defaults = LocalConfig::default();
    LocalConfig {
        models_dir: raw
            .models_dir
            .as_ref()
            .and_then(|raw| admin::path(raw, "models_dir", "local", out))
            .unwrap_or(defaults.models_dir),
        threads: number(raw.threads.as_ref(), "threads", THREADS, out).unwrap_or(defaults.threads),
        keep_loaded_minutes: number(
            raw.keep_loaded_minutes.as_ref(),
            "keep_loaded_minutes",
            KEEP_LOADED_MINUTES,
            out,
        )
        .unwrap_or(defaults.keep_loaded_minutes),
    }
}

/// The whole number that `field` of `[local]` sets, one of `range`.
fn number(
    raw: Option<&Spanned<Whole>>,
    field: &str,
    range: RangeInclusive<u16>,
    out: &mut Findings,
) -> Option<u16> {
    let raw = raw?;
    let value = raw
        .get_ref()
        .0
        .and_then(|value| u16::try_from(value).ok())
        .filter(|value| range.contains(value));
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!(
                "`{field}` of `[local]` must be a whole number from {} to {}",
                range.start(),
                range.end()
            ),
        );
    }
    value
}

/// Finds what a provider entry of [`LOCAL_KIND`] writes and has no use for.
/// Refused and not ignored: a `proxy` that does nothing would mislead.
pub(super) fn no_way_out(raw: &RawProvider, out: &mut Findings) {
    let written = [
        ("base_url", raw.base_url.as_ref().map(Spanned::span)),
        ("credentials", raw.credentials.as_ref().map(Spanned::span)),
        ("strategy", raw.strategy.as_ref().map(Spanned::span)),
        ("passthrough", raw.passthrough.as_ref().map(Spanned::span)),
        ("proxy", raw.proxy.as_ref().map(Spanned::span)),
        (
            "key_proxies",
            raw.key_proxies.keys().next().map(Spanned::span),
        ),
    ];
    for (field, span) in written {
        if let Some(span) = span {
            out.push(
                span.start,
                ConfigErrorKind::NotForLocal,
                format!(
                    "a provider of kind `{LOCAL_KIND}` runs on this computer and takes no \
                     `{field}`"
                ),
            );
        }
    }
}
