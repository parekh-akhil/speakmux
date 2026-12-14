//! What a configuration that loads still needs before a server can serve it.

use super::load::auth_places;
use super::{Config, ConfigError, ConfigErrorKind, Position, SecretRef, SecretSource};

impl Config {
    /// Every reason a server could not start with this configuration as it
    /// is, given the environment `env`. An empty list means it can.
    ///
    /// [`load`](super::load) checks what a file says; this checks what
    /// serving it needs. While authentication is on (`enabled` in
    /// `[server.auth]`, `true` by default):
    ///
    /// - no gateway key listed is an error of kind [`ConfigErrorKind::NoKeys`],
    ///   at the `keys` list, else at `enabled`, else at the `[server.auth]`
    ///   table, else without a position;
    /// - each gateway key whose environment variable `env` does not have, or
    ///   has only whitespace in, is an error of kind
    ///   [`ConfigErrorKind::SecretNotSet`] at the place of the key. The
    ///   message names the variable, never a value.
    ///
    /// With authentication off nothing is required, whether keys are listed
    /// or not. `text` and `file_name` are the text this configuration was
    /// loaded from and the name given to `load`; they serve only to say
    /// where each problem is. The `serve` command refuses to start on any of
    /// these errors, and `check-config` reports them.
    #[must_use]
    pub fn serving_problems(
        &self,
        text: &str,
        file_name: &str,
        env: &dyn SecretSource,
    ) -> Vec<ConfigError> {
        let auth = &self.server.auth;
        if !auth.enabled {
            return Vec::new();
        }
        let places = auth_places(text);
        let error = |position: Option<Position>, kind, message| ConfigError {
            file: Some(file_name.to_owned()),
            position,
            kind,
            message,
        };
        if auth.keys.is_empty() {
            return vec![error(places.missing, ConfigErrorKind::NoKeys, no_keys())];
        }
        auth.keys
            .iter()
            .enumerate()
            .filter(|(_, key)| !key.is_set(env))
            .map(|(place, key)| {
                let at = places.keys.get(place).copied();
                error(at, ConfigErrorKind::SecretNotSet, not_set(key))
            })
            .collect()
    }
}

/// The message for authentication on without a key.
fn no_keys() -> String {
    "authentication is on (`enabled` in `[server.auth]`, `true` by default) and no gateway \
     key is listed, so the server could not start: write `keys = [\"env:NAME\"]` in \
     `[server.auth]`, or `enabled = false` there while `listen` is a loopback address"
        .to_owned()
}

/// The message for a gateway key whose variable is not set.
fn not_set(key: &SecretRef) -> String {
    format!(
        "gateway key `{key}` in `[server.auth]`: environment variable `{}` is not set or is \
         empty; authentication is on, so the server could not start",
        key.name()
    )
}
