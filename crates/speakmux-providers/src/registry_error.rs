//! What can go wrong while providers are built from a configuration.

use std::fmt;

use speakmux_core::config::{ChainKind, Position, model_positions, provider_positions};

/// The kind of a [`RegistryError`]. Code and tests match on it; the text of a
/// message may change, a kind does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistryErrorKind {
    /// No adapter has the kind the entry names.
    UnknownKind,
    /// The kind needs a `base_url` and the entry has none.
    BaseUrlMissing,
    /// The kind has a fixed address and the entry sets a `base_url`.
    BaseUrlNotAllowed,
    /// An environment variable a credential refers to is unset or empty.
    SecretNotSet,
    /// The HTTP client that every target shares could not be built.
    HttpClient,
    /// The adapter itself could not be built.
    Adapter,
    /// The manifest the kind embeds could not be read.
    Manifest,
    /// A model in the `stt_models` or `tts_models` of an entry that its
    /// kind's manifest does not list for that side. [`RegistryError::model`]
    /// gives the list and the place in it.
    UnknownModel,
}

impl RegistryErrorKind {
    /// A stable name for the kind in lowercase with underscores, for output
    /// that a program reads, such as the problems the web page shows.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::UnknownKind => "unknown_kind",
            Self::BaseUrlMissing => "base_url_missing",
            Self::BaseUrlNotAllowed => "base_url_not_allowed",
            Self::SecretNotSet => "secret_not_set",
            Self::HttpClient => "http_client",
            Self::Adapter => "adapter",
            Self::Manifest => "manifest",
            Self::UnknownModel => "unknown_model",
        }
    }
}

/// One problem found while a provider was built.
///
/// It prints as `` provider `<entry>`: <message> ``, or as the message alone
/// when it is not about one entry. Neither holds a credential or a base URL.
/// The entry name is the one in the configuration, which
/// [`load`](speakmux_core::config::load) has checked to be an ordinary name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryError {
    entry: Option<String>,
    model: Option<(ChainKind, usize)>,
    kind: RegistryErrorKind,
    message: String,
}

impl RegistryError {
    pub(super) fn new(kind: RegistryErrorKind, message: String) -> Self {
        Self {
            entry: None,
            model: None,
            kind,
            message,
        }
    }

    /// This error as one about the model at place `place` of the list of
    /// models of side `side` of an entry.
    pub(super) fn at_model(self, side: ChainKind, place: usize) -> Self {
        Self {
            model: Some((side, place)),
            ..self
        }
    }

    /// This error as one about the provider entry named `entry`.
    pub(super) fn about(self, entry: &str) -> Self {
        Self {
            entry: Some(entry.to_owned()),
            ..self
        }
    }

    /// The name of the provider entry the error is about. `None` for an error
    /// from [`build`](super::build), which is not given an entry, and for a
    /// failure to build the HTTP client, which all entries share.
    #[must_use]
    pub fn entry(&self) -> Option<&str> {
        self.entry.as_deref()
    }

    /// The model the error is about: the side of its list (`stt_models` or
    /// `tts_models` of the entry) and its place in that list, counted from
    /// 0. `None` for an error that is not about one model.
    #[must_use]
    pub fn model(&self) -> Option<(ChainKind, usize)> {
        self.model
    }

    /// The kind of problem.
    #[must_use]
    pub fn kind(&self) -> RegistryErrorKind {
        self.kind
    }

    /// What is wrong and what is allowed, without the entry name.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(entry) = &self.entry {
            write!(f, "provider `{entry}`: ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for RegistryError {}

/// Every problem found while the targets of one configuration were built, in
/// the order of the entry names and, within an entry, of its credentials. It
/// holds at least one error and prints one error per line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryErrors(Vec<RegistryError>);

impl RegistryErrors {
    pub(super) fn new(errors: Vec<RegistryError>) -> Self {
        Self(errors)
    }

    /// The errors, in the order they were found.
    #[must_use]
    pub fn errors(&self) -> &[RegistryError] {
        &self.0
    }

    /// The errors, each with its place in `text`, the configuration they
    /// were found in: that of the model it is about, else that of the name
    /// of its entry, else none.
    #[must_use]
    pub fn placed(self, text: &str) -> Vec<(Option<Position>, RegistryError)> {
        let entries = provider_positions(text);
        let stt = model_positions(text, ChainKind::Stt);
        let tts = model_positions(text, ChainKind::Tts);
        let place = |error: &RegistryError| {
            let name = error.entry()?;
            match error.model() {
                Some((ChainKind::Stt, place)) => stt.get(name)?.get(place).copied(),
                Some((ChainKind::Tts, place)) => tts.get(name)?.get(place).copied(),
                None => entries.get(name).copied(),
            }
        };
        self.0
            .into_iter()
            .map(|error| (place(&error), error))
            .collect()
    }
}

impl IntoIterator for RegistryErrors {
    type Item = RegistryError;
    type IntoIter = std::vec::IntoIter<RegistryError>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl fmt::Display for RegistryErrors {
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

impl std::error::Error for RegistryErrors {}
