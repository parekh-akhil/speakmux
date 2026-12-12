//! References to secrets. A configuration holds the reference, never the
//! secret.

use std::collections::BTreeMap;
use std::fmt;

use super::{ConfigError, ConfigErrorKind};
use crate::speech::Credential;

const ENV_PREFIX: &str = "env:";

/// A reference to a secret, written `env:NAME`: the secret is the value of the
/// environment variable `NAME`.
///
/// It holds the name only. Its `Debug` and `Display` output is `env:NAME`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SecretRef {
    name: String,
}

impl SecretRef {
    /// Reads a reference written `env:NAME`.
    ///
    /// `NAME` is an environment variable name: ASCII letters, digits and `_`,
    /// not starting with a digit. Anything else gives `None`. There is no
    /// error value that could carry the text, because text that is not a
    /// reference may be a secret.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let name = text.strip_prefix(ENV_PREFIX)?;
        is_variable_name(name).then(|| Self {
            name: name.to_owned(),
        })
    }

    /// The name of the environment variable.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Reads the secret from `env`.
    ///
    /// # Errors
    ///
    /// Returns an error of kind [`ConfigErrorKind::SecretNotSet`] when the
    /// variable is not set, or is empty or only whitespace. The message names
    /// the variable. The error has no file and no position.
    pub fn resolve(&self, env: &dyn SecretSource) -> Result<Credential, ConfigError> {
        env.get(&self.name)
            .map(Credential::new)
            .filter(|credential| !credential.expose().is_empty())
            .ok_or_else(|| ConfigError {
                file: None,
                position: None,
                kind: ConfigErrorKind::SecretNotSet,
                message: format!(
                    "environment variable `{}` is not set or is empty",
                    self.name
                ),
            })
    }
}

impl SecretRef {
    /// Whether [`resolve`](Self::resolve) would find the secret in `source`.
    /// The value is not read out.
    #[must_use]
    pub fn is_set(&self, source: &dyn SecretSource) -> bool {
        source.is_set(&self.name)
    }
}

impl fmt::Display for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{ENV_PREFIX}{}", self.name)
    }
}

impl fmt::Debug for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

fn is_variable_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Where the value of an environment variable comes from.
///
/// The gateway uses [`ProcessEnv`]. A test uses a map, so that it never
/// depends on the environment it runs in.
pub trait SecretSource {
    /// The value of the variable `name`, or `None` when it is not set.
    fn get(&self, name: &str) -> Option<String>;

    /// Whether the variable `name` is set to something other than
    /// whitespace, which is what [`SecretRef::resolve`] needs. It answers
    /// without handing out the value, so a report can say which variables are
    /// missing.
    fn is_set(&self, name: &str) -> bool {
        self.get(name).is_some_and(|value| !value.trim().is_empty())
    }
}

/// The environment of the running process.
///
/// A variable whose value is not valid Unicode counts as not set.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessEnv;

impl SecretSource for ProcessEnv {
    fn get(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}

/// A fixed set of variables, for tests.
impl SecretSource for BTreeMap<String, String> {
    fn get(&self, name: &str) -> Option<String> {
        BTreeMap::get(self, name).cloned()
    }
}
