//! What a configuration that loads still needs before a server can serve it.

use std::collections::BTreeSet;

use super::load::{auth_places, credential_places};
use super::{
    Config, ConfigError, ConfigErrorKind, Origin, Position, ProxyConfig, SecretRef, SecretSource,
};

impl Config {
    /// Every reason a server could not start with this configuration as it
    /// is, given the environment `env`. An empty list means it can.
    ///
    /// [`load`](super::load) checks what a file says; this checks what
    /// serving it needs:
    ///
    /// - while authentication is on (`enabled` in `[server.auth]`, `true` by
    ///   default), no gateway key listed is an error of kind
    ///   [`ConfigErrorKind::NoKeys`], at the `keys` list, else at `enabled`,
    ///   else at the `[server.auth]` table, else without a position;
    /// - while authentication is on, each gateway key whose environment
    ///   variable `env` does not have, or has only whitespace in, is an error
    ///   of kind [`ConfigErrorKind::SecretNotSet`] at the place of the key;
    /// - each credential of a provider entry whose variable is not set in the
    ///   same sense is an error of kind [`ConfigErrorKind::SecretNotSet`] at
    ///   the place of the credential, naming the entry.
    ///
    /// - the admin key of `[billing.openai]`, when the table is set and its
    ///   variable is not set, is an error of kind
    ///   [`ConfigErrorKind::SecretNotSet`] with no place;
    ///
    /// - so is each user name and password of a proxy whose variable is not
    ///   set, naming the proxy;
    ///
    /// - so is the key of `[metrics]` and each header of
    ///   `[metrics.otlp]` while the section is on;
    ///
    /// - and so is the key of the language model of a voice agent, naming the
    ///   agent.
    ///
    /// A message names the variable, never a value. With authentication off
    /// no gateway key is required, whether keys are listed or not. The
    /// errors come in this order: the gateway's, then those of each entry by
    /// its name, each in the order of its list, then the admin key's, then those
    /// of each proxy by its name, then those of `[metrics]` and of each agent by
    /// its name.
    ///
    /// `text` and `file_name` are the text this configuration was loaded
    /// from and the name given to `load`; they serve only to say where each
    /// problem is. The `serve` command refuses to start on any of these
    /// errors, and `check-config` reports them.
    #[must_use]
    pub fn serving_problems(
        &self,
        text: &str,
        file_name: &str,
        env: &dyn SecretSource,
    ) -> Vec<ConfigError> {
        let error = |position: Option<Position>, kind, message| ConfigError {
            file: Some(file_name.to_owned()),
            position,
            kind,
            message,
        };
        let mut problems = self.gateway_problems(text, env, &error);
        let places = credential_places(text);
        for (name, entry) in &self.providers {
            let at = places.get(name);
            let unset = entry.credentials.iter().enumerate();
            problems.extend(unset.filter(|(_, credential)| !credential.is_set(env)).map(
                |(place, credential)| {
                    let position = at.and_then(|at| at.get(place)).copied();
                    let message = credential_not_set(name, credential);
                    error(position, ConfigErrorKind::SecretNotSet, message)
                },
            ));
        }
        if let Some(openai) = &self.billing.openai
            && !openai.admin_key.is_set(env)
        {
            let message = format!(
                "`admin_key` of `[billing.openai]`: {}",
                openai.admin_key.missing()
            );
            problems.push(error(None, ConfigErrorKind::SecretNotSet, message));
        }
        for (name, proxy) in &self.proxies {
            let unset = proxy.secrets().filter(|secret| !secret.is_set(env));
            problems.extend(unset.map(|secret| {
                let message = format!("proxy `{name}`: {}", secret.missing());
                error(None, ConfigErrorKind::SecretNotSet, message)
            }));
        }
        for (field, secret) in self.metrics.secrets() {
            if !secret.is_set(env) {
                let message = format!("{field}: {}", secret.missing());
                problems.push(error(None, ConfigErrorKind::SecretNotSet, message));
            }
        }
        for (name, agent) in &self.agents {
            if let Some(key) = agent.llm.key.as_ref().filter(|key| !key.is_set(env)) {
                let message = format!("agent `{name}`: `key` of `llm`: {}", key.missing());
                problems.push(error(None, ConfigErrorKind::SecretNotSet, message));
            }
        }
        problems
    }

    /// The names of the environment variables that serving reads, for the
    /// gateway keys, the credentials, the admin key of `[billing.openai]`,
    /// the proxies, `[metrics]` while it is on and the language models of the
    /// agents, in the order of the names.
    #[must_use]
    pub fn environment_variables(&self) -> BTreeSet<&str> {
        let auth = &self.server.auth;
        let keys = auth.keys.iter().filter(|_| auth.enabled);
        let credentials = self.providers.values().flat_map(|entry| &entry.credentials);
        let billing = self.billing.openai.iter().map(|openai| &openai.admin_key);
        keys.chain(credentials)
            .chain(billing)
            .chain(self.proxies.values().flat_map(ProxyConfig::secrets))
            .chain(self.metrics.secrets().map(|(_, secret)| secret))
            .chain(
                self.agents
                    .values()
                    .filter_map(|agent| agent.llm.key.as_ref()),
            )
            .filter(|secret| secret.origin() == Origin::Env)
            .map(SecretRef::name)
            .collect()
    }

    /// What serving needs of `[server.auth]`.
    fn gateway_problems(
        &self,
        text: &str,
        env: &dyn SecretSource,
        error: &dyn Fn(Option<Position>, ConfigErrorKind, String) -> ConfigError,
    ) -> Vec<ConfigError> {
        let auth = &self.server.auth;
        if !auth.enabled {
            return Vec::new();
        }
        let places = auth_places(text);
        if auth.keys.is_empty() {
            return vec![error(places.missing, ConfigErrorKind::NoKeys, no_keys())];
        }
        auth.keys
            .iter()
            .enumerate()
            .filter(|(_, key)| !key.is_set(env))
            .map(|(place, key)| {
                let at = places.keys.get(place).copied();
                error(at, ConfigErrorKind::SecretNotSet, key_not_set(key))
            })
            .collect()
    }
}

/// The message for authentication on without a key.
fn no_keys() -> String {
    "authentication is on (`enabled` in `[server.auth]`, `true` by default) and no gateway \
     key is listed, so the server could not start: write `keys = [\"env:NAME\"]` in \
     `[server.auth]`, or `enabled = false` there while `listen` is a loopback address \
     (127.0.0.0/8, ::1 or localhost)"
        .to_owned()
}

/// The message for a gateway key whose variable is not set.
fn key_not_set(key: &SecretRef) -> String {
    format!(
        "gateway key `{key}` in `[server.auth]`: {}; authentication is on, so the server could \
         not start",
        key.missing()
    )
}

/// The message for a credential of the entry `entry` whose variable is not
/// set.
fn credential_not_set(entry: &str, credential: &SecretRef) -> String {
    format!(
        "provider `{entry}`: credential `{credential}`: {}, so the server could not start",
        credential.missing()
    )
}
