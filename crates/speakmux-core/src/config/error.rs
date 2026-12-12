//! What is wrong with a configuration file, and where.

use std::fmt;

/// A place in a configuration file. Both numbers start at 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    /// The line.
    pub line: usize,
    /// The column, counted in characters, not bytes.
    pub column: usize,
}

impl Position {
    /// The position of byte `offset` in `text`. An offset past the end, or
    /// inside a character, gives the position of the end of the text.
    pub(super) fn at(text: &str, offset: usize) -> Self {
        let before = text.get(..offset).unwrap_or(text);
        let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
        Self {
            line: before.matches('\n').count() + 1,
            column: before[line_start..].chars().count() + 1,
        }
    }
}

/// The kind of a [`ConfigError`]. Code and tests match on it; the text of a
/// message may change, a kind does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConfigErrorKind {
    /// The file is not valid TOML. The parser stops at the first such problem.
    Syntax,
    /// A key that no table of the configuration has.
    UnknownKey,
    /// A key that must be written is absent.
    MissingKey,
    /// A value of the wrong type, such as text where a number belongs.
    WrongType,
    /// A provider or chain name with a character other than a lowercase
    /// letter, a digit, `-` or `_`, or an empty name.
    InvalidName,
    /// A `strategy` that is not one of the known strategies.
    UnknownStrategy,
    /// A chain `kind` that is not `stt` or `tts`.
    UnknownChainKind,
    /// A number outside the range its field allows.
    OutOfRange,
    /// A value above the limit another field sets: `base_delay_ms` above
    /// `max_delay_ms`, `failure_cooldown_ms` above `max_cooldown_ms`, or a
    /// step deadline above the chain deadline.
    ExceedsLimit,
    /// A credential that is not written `env:NAME`.
    InvalidSecretRef,
    /// A `base_url` that is not an absolute `http` or `https` URL.
    InvalidUrl,
    /// A target that is not written `provider/model`.
    InvalidTarget,
    /// A target that names a provider the file does not configure.
    UnknownProvider,
    /// A provider without a credential.
    NoCredentials,
    /// A step without a target.
    NoTargets,
    /// A chain without a step.
    NoSteps,
    /// A referenced environment variable is unset or empty. This kind comes
    /// from resolving a secret, never from loading a file.
    SecretNotSet,
}

impl ConfigErrorKind {
    /// Every kind, in the order of the declaration.
    pub const ALL: [Self; 17] = [
        Self::Syntax,
        Self::UnknownKey,
        Self::MissingKey,
        Self::WrongType,
        Self::InvalidName,
        Self::UnknownStrategy,
        Self::UnknownChainKind,
        Self::OutOfRange,
        Self::ExceedsLimit,
        Self::InvalidSecretRef,
        Self::InvalidUrl,
        Self::InvalidTarget,
        Self::UnknownProvider,
        Self::NoCredentials,
        Self::NoTargets,
        Self::NoSteps,
        Self::SecretNotSet,
    ];

    /// A stable name for the kind in lowercase with underscores, for output
    /// that a program reads.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::UnknownKey => "unknown_key",
            Self::MissingKey => "missing_key",
            Self::WrongType => "wrong_type",
            Self::InvalidName => "invalid_name",
            Self::UnknownStrategy => "unknown_strategy",
            Self::UnknownChainKind => "unknown_chain_kind",
            Self::OutOfRange => "out_of_range",
            Self::ExceedsLimit => "exceeds_limit",
            Self::InvalidSecretRef => "invalid_secret_ref",
            Self::InvalidUrl => "invalid_url",
            Self::InvalidTarget => "invalid_target",
            Self::UnknownProvider => "unknown_provider",
            Self::NoCredentials => "no_credentials",
            Self::NoTargets => "no_targets",
            Self::NoSteps => "no_steps",
            Self::SecretNotSet => "secret_not_set",
        }
    }
}

/// One problem with a configuration.
///
/// It prints as `file:line:column: message`, without the parts it does not
/// know. A message never repeats the value of a credential field, because that
/// value may be a key written there by mistake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    /// The file name given to [`load`](super::load), when the error comes from
    /// a file.
    pub file: Option<String>,
    /// Where in the file the problem is, when known.
    pub position: Option<Position>,
    /// The kind of problem.
    pub kind: ConfigErrorKind,
    /// What is wrong and what is allowed.
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(file) = &self.file {
            write!(f, "{file}:")?;
            if let Some(at) = self.position {
                write!(f, "{}:{}:", at.line, at.column)?;
            }
            f.write_str(" ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

/// Every problem found in one configuration file, in file order. It holds at
/// least one error.
///
/// It prints one error per line. A file that is not valid TOML gives one
/// error only, because the parser stops there; so does a key the
/// configuration does not have and a value of the wrong type. Every other
/// problem of a file is found in the same pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigErrors(Vec<ConfigError>);

impl ConfigErrors {
    pub(super) fn new(errors: Vec<ConfigError>) -> Self {
        Self(errors)
    }

    /// The errors, in file order.
    #[must_use]
    pub fn errors(&self) -> &[ConfigError] {
        &self.0
    }
}

impl IntoIterator for ConfigErrors {
    type Item = ConfigError;
    type IntoIter = std::vec::IntoIter<ConfigError>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl fmt::Display for ConfigErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, error) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{error}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ConfigErrors {}

/// The problems found so far while one file is checked, each with the byte
/// offset it was found at.
#[derive(Debug, Default)]
pub(super) struct Findings(Vec<(usize, ConfigErrorKind, String)>);

impl Findings {
    /// Records a problem found at byte `offset` of the text.
    pub(super) fn push(&mut self, offset: usize, kind: ConfigErrorKind, message: String) {
        self.0.push((offset, kind, message));
    }

    /// The findings as errors in file order, or `None` when there are none.
    /// Findings at the same place keep the order they were recorded in.
    pub(super) fn into_errors(mut self, text: &str, file: &str) -> Option<ConfigErrors> {
        if self.0.is_empty() {
            return None;
        }
        self.0.sort_by_key(|(offset, _, _)| *offset);
        let errors = self
            .0
            .into_iter()
            .map(|(offset, kind, message)| ConfigError {
                file: Some(file.to_owned()),
                position: Some(Position::at(text, offset)),
                kind,
                message,
            })
            .collect();
        Some(ConfigErrors::new(errors))
    }
}
