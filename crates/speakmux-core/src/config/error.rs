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

/// Declares [`ConfigErrorKind`] with `ALL` and `code` from one list, so a kind
/// cannot be added without a place in `ALL` and a code.
macro_rules! kinds {
    ($( $(#[$doc:meta])* $variant:ident => $code:literal, )+) => {
        /// The kind of a [`ConfigError`]. Code and tests match on it; the text
        /// of a message may change, a kind does not.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ConfigErrorKind {
            $( $(#[$doc])* $variant, )+
        }

        impl ConfigErrorKind {
            /// Every kind, in the order of the declaration.
            pub const ALL: [Self; [$( $code ),+].len()] = [$( Self::$variant ),+];

            /// A stable name for the kind in lowercase with underscores, for
            /// output that a program reads.
            #[must_use]
            pub fn code(self) -> &'static str {
                match self {
                    $( Self::$variant => $code, )+
                }
            }
        }
    };
}

kinds! {
    /// The file is not valid TOML. The parser stops at the first such problem.
    Syntax => "syntax",
    /// A key that no table of the configuration has.
    UnknownKey => "unknown_key",
    /// A key that must be written is absent.
    MissingKey => "missing_key",
    /// A value of the wrong type, such as text where a number belongs.
    WrongType => "wrong_type",
    /// A provider name, a chain name or a provider `kind` that is empty, longer
    /// than 64 characters, or has a character other than a lowercase letter,
    /// a digit, `-` or `_`.
    InvalidName => "invalid_name",
    /// A `strategy` that is not one of the known strategies.
    UnknownStrategy => "unknown_strategy",
    /// A chain `kind` that is not `stt` or `tts`.
    UnknownChainKind => "unknown_chain_kind",
    /// A number outside the range its field allows, or too large for any
    /// field.
    OutOfRange => "out_of_range",
    /// A value above the limit another field sets: `base_delay_ms` above
    /// `max_delay_ms`, `failure_cooldown_ms` above `max_cooldown_ms`, or a
    /// step deadline above the chain deadline.
    ExceedsLimit => "exceeds_limit",
    /// A credential or a gateway key that is not written `env:NAME`.
    InvalidSecretRef => "invalid_secret_ref",
    /// A `base_url` that is not an absolute `http` or `https` URL with a
    /// host, or that holds a user name, a password, a query or a fragment.
    /// Also the `url` of a proxy that is not `http`, `https` or `socks5`, or
    /// that holds more than a host and a port.
    InvalidUrl => "invalid_url",
    /// A target that is not written `provider/model`, or whose model breaks
    /// the rule for models.
    InvalidTarget => "invalid_target",
    /// A target that names a provider the file does not configure.
    UnknownProvider => "unknown_provider",
    /// A provider without a credential.
    NoCredentials => "no_credentials",
    /// A step without a target.
    NoTargets => "no_targets",
    /// A chain without a step.
    NoSteps => "no_steps",
    /// The same credential twice in one provider, or the same target twice in
    /// one step: with `round_robin` it would get a double share unnoticed.
    /// Also the same gateway key twice, or the same model twice in the
    /// `stt_models` or `tts_models` of a provider.
    Duplicate => "duplicate",
    /// A referenced environment variable is unset or empty. This kind comes
    /// from resolving a secret or from
    /// [`Config::serving_problems`](super::Config::serving_problems), never
    /// from loading a file.
    SecretNotSet => "secret_not_set",
    /// An entry of the `stt_models` or `tts_models` of a provider that
    /// breaks the rule for models.
    InvalidModel => "invalid_model",
    /// A `listen` that is not an IP address and a port, or `localhost` and a
    /// port.
    InvalidAddress => "invalid_address",
    /// A `default_speech_format` that is not the name of an audio format.
    UnknownFormat => "unknown_format",
    /// Authentication on without a gateway key. This kind comes from
    /// [`Config::serving_problems`](super::Config::serving_problems), never
    /// from loading a file.
    NoKeys => "no_keys",
    /// Authentication off while `listen` is not a loopback address.
    AuthRequired => "auth_required",
    /// A `display_name` that is empty, longer than 60 characters, only
    /// whitespace, or holds a control or invisible format character.
    InvalidDisplayName => "invalid_display_name",
    /// A `path` of `[store]` that is empty, too long, or holds a control
    /// character.
    InvalidPath => "invalid_path",
    /// A language code that is not parts of letters and digits joined by
    /// single `-`, with a first part of 2 to 8 letters, or that is longer
    /// than 35 characters.
    InvalidLanguage => "invalid_language",
    /// A voice that is empty, only whitespace, longer than 200 characters, or
    /// holds a control character or an invisible format character.
    InvalidVoice => "invalid_voice",
    /// An alias without a voice for any target.
    NoVoices => "no_voices",
    /// A name in `[language.scripts]` that is not the name of a script.
    UnknownScript => "unknown_script",
    /// A chain in `languages` that the file does not define.
    UnknownChain => "unknown_chain",
    /// A setting that a chain of the other kind does not take: `default_voice`
    /// or `default_language` on a chain of speech to text, or a chain in
    /// `languages` of the other kind.
    WrongChainKind => "wrong_chain_kind",
    /// A chain in `languages` that is the chain itself or has `languages` of
    /// its own: a language names one other chain, and that is the end.
    NestedLanguageChain => "nested_language_chain",
    /// A name in `[voices.display_names]` that is not an alias of
    /// `[voices.aliases]`.
    UnknownAlias => "unknown_alias",
    /// A `unit` of a price in `[prices]` that is not one of the units of a
    /// price.
    UnknownUnit => "unknown_unit",
    /// An `as_of` of a price in `[prices]` that is not a date written
    /// `YYYY-MM-DD`.
    InvalidDate => "invalid_date",
    /// A price in `[prices]` whose fields do not go together: an `amount`
    /// with a price per token, `tokens` with a flat price, no rate at all,
    /// or `min_billed_seconds` or `prompt_addon` with a price that is not
    /// per audio hour.
    InvalidPrice => "invalid_price",
    /// A `proxy` that names a proxy the file does not have.
    UnknownProxy => "unknown_proxy",
    /// A name in `key_proxies` of a provider that is not one of its
    /// credentials.
    UnknownCredential => "unknown_credential",
    /// A `username` of a proxy that is empty, too long, or holds a `:` or a
    /// control character.
    InvalidUsername => "invalid_username",
    /// A `passthrough` of a provider that is not `off`, `speech` or `all`.
    UnknownPassthrough => "unknown_passthrough",
    /// A provider that runs on this computer with a setting that only one with
    /// an address has, such as `credentials`.
    NotForLocal => "not_for_local",
    /// A `temporality` that is not one speakmux knows.
    UnknownTemporality => "unknown_temporality",
}

/// One problem with a configuration.
///
/// It prints as `file:line:column: message`, without the parts it does not
/// know. A message never repeats the value of a credential field or of a base
/// URL, nor a name that is not an ordinary and short one (see
/// [`is_shown_name`](super::is_shown_name)), because any of them may be a key
/// written there by mistake.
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

    /// How many findings there are so far.
    pub(super) fn len(&self) -> usize {
        self.0.len()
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
