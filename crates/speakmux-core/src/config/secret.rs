//! References to secrets. A configuration holds the reference, never the
//! secret: `env:NAME` for an environment variable, `secret:NAME` for a key
//! in the secrets file ([`SecretsFile`](super::SecretsFile)).

use std::collections::BTreeMap;
use std::fmt;

use super::{ConfigError, ConfigErrorKind};
use crate::speech::Credential;

/// The start of a reference to an environment variable.
pub(super) const ENV_PREFIX: &str = "env:";
const SECRET_PREFIX: &str = "secret:";

/// Where the secret of a [`SecretRef`] is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Origin {
    /// An environment variable, `env:NAME`.
    Env,
    /// A key of the secrets file, `secret:NAME`.
    SecretsFile,
}

/// A reference to a secret, written `env:NAME`, the value of the environment
/// variable `NAME`, or `secret:NAME`, the key `NAME` of the secrets file.
///
/// It holds the name only. Its `Debug` and `Display` output is the
/// reference as written.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SecretRef {
    origin: Origin,
    name: String,
}

impl SecretRef {
    /// Reads a reference written `env:NAME` or `secret:NAME`.
    ///
    /// `NAME` is ASCII letters, digits and `_`, not starting with a digit,
    /// as an environment variable's name is. Anything else gives `None`.
    /// There is no error value that could carry the text, because text that
    /// is not a reference may be a secret.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (origin, name) = if let Some(name) = text.strip_prefix(ENV_PREFIX) {
            (Origin::Env, name)
        } else {
            (Origin::SecretsFile, text.strip_prefix(SECRET_PREFIX)?)
        };
        is_variable_name(name).then(|| Self {
            origin,
            name: name.to_owned(),
        })
    }

    /// A reference to the key `name` of the secrets file, or `None` when
    /// `name` does not follow the rule for names.
    #[must_use]
    pub fn secret(name: &str) -> Option<Self> {
        is_variable_name(name).then(|| Self {
            origin: Origin::SecretsFile,
            name: name.to_owned(),
        })
    }

    /// The name of the environment variable or of the key.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where the secret is kept.
    #[must_use]
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// What is missing when the secret is not found, in words: `environment
    /// variable `NAME` is not set or is empty`, or `key `NAME` is not in the
    /// secrets file`.
    #[must_use]
    pub fn missing(&self) -> String {
        match self.origin {
            Origin::Env => format!(
                "environment variable `{}` is not set or is empty",
                self.name
            ),
            Origin::SecretsFile => format!("key `{}` is not in the secrets file", self.name),
        }
    }

    /// The value from `source`, without checking that it is not empty.
    fn value(&self, source: &dyn SecretSource) -> Option<String> {
        match self.origin {
            Origin::Env => source.get(&self.name),
            Origin::SecretsFile => source.secret(&self.name),
        }
    }

    /// Reads the secret from `env`.
    ///
    /// # Errors
    ///
    /// Returns an error of kind [`ConfigErrorKind::SecretNotSet`] when the
    /// variable or the key is not set, or is empty or only whitespace. The
    /// message names it ([`missing`](Self::missing)). The error has no file
    /// and no position.
    pub fn resolve(&self, env: &dyn SecretSource) -> Result<Credential, ConfigError> {
        self.value(env)
            .map(Credential::new)
            .filter(|credential| !credential.expose().is_empty())
            .ok_or_else(|| ConfigError {
                file: None,
                position: None,
                kind: ConfigErrorKind::SecretNotSet,
                message: self.missing(),
            })
    }
}

impl SecretRef {
    /// Whether [`resolve`](Self::resolve) would find the secret in `source`.
    /// The value is not read out.
    #[must_use]
    pub fn is_set(&self, source: &dyn SecretSource) -> bool {
        match self.origin {
            Origin::Env => source.is_set(&self.name),
            Origin::SecretsFile => self
                .value(source)
                .is_some_and(|value| !value.trim().is_empty()),
        }
    }
}

impl fmt::Display for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let prefix = match self.origin {
            Origin::Env => ENV_PREFIX,
            Origin::SecretsFile => SECRET_PREFIX,
        };
        write!(f, "{prefix}{}", self.name)
    }
}

impl fmt::Debug for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Whether `name` may follow `env:` or `secret:`: ASCII letters, digits and
/// `_`, not starting with a digit.
#[must_use]
pub fn is_variable_name(name: &str) -> bool {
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

    /// The key `name` of the secrets file, or `None` when it has none. A
    /// source without a secrets file has no key.
    fn secret(&self, name: &str) -> Option<String> {
        let _ = name;
        None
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
