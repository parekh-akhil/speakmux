//! The settings of the web page's admin: `[admin]` and `[store]`.

use std::path::PathBuf;

use toml::Spanned;

use super::ConfigErrorKind;
use super::error::Findings;
use super::raw::{RawAdmin, RawStore};

/// The default `path` of `[store]`.
const DEFAULT_STORE_PATH: &str = "speakmux.db";

/// The longest `path` of `[store]`, in characters.
pub const MAX_PATH_LENGTH: usize = 1024;

/// `[admin]`: who may use the web page's admin API.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdminConfig {
    /// Whether the admin API answers a request from another computer.
    /// Default `false`: only a request whose peer is a loopback address is
    /// answered. With `true` the session cookie is sent over HTTPS only, so
    /// the gateway needs a proxy with HTTPS in front of it.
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
    let path = raw.path.as_ref().and_then(|raw| path(raw, out));
    path.map_or_else(StoreConfig::default, |path| StoreConfig { path })
}

/// A `path` of `[store]`: 1 to [`MAX_PATH_LENGTH`] characters, none a
/// control character.
fn path(raw: &Spanned<String>, out: &mut Findings) -> Option<PathBuf> {
    let text = raw.get_ref();
    let length = text.chars().count();
    if length == 0 || length > MAX_PATH_LENGTH || text.chars().any(char::is_control) {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidPath,
            format!(
                "`path` of `[store]` must be a file path of 1 to {MAX_PATH_LENGTH} characters \
                 without control characters"
            ),
        );
        return None;
    }
    Some(PathBuf::from(text))
}
