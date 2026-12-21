//! Provider manifests: the `provider.toml` file each provider carries.

mod capability;
mod price;
mod types;
mod validate;

pub use capability::{
    COMMON_CAPABILITIES, Evidence, STT_CAPABILITIES, SectionName, TTS_CAPABILITIES,
    effective_status, evidence,
};
pub use price::{
    AUDIO_TOKENS_PER_SECOND, Basis, Billed, CHARACTERS_PER_TOKEN, Estimate, Price, PriceChange,
    PriceUnit, TRANSCRIPT_TOKENS_PER_MINUTE, TokenRates,
};
pub use types::{Auth, Capability, Date, Group, Kind, Manifest, Model, Section, Status};
pub use validate::{Rule, Violation, validate};

/// Manifest schema version this crate reads.
pub const SCHEMA_VERSION: u32 = 1;

/// Why a manifest could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    /// The text is not valid TOML or does not match the manifest shape.
    #[error("{}", match line {
        Some(line) => format!("line {line}: {message}"),
        None => message.clone(),
    })]
    Toml {
        /// The parser's description of the problem.
        message: String,
        /// One-based line the problem was found on, when known.
        line: Option<usize>,
    },
    /// The text is empty or whitespace only.
    #[error("manifest is empty")]
    Empty,
}

/// Parses manifest text into a [`Manifest`].
///
/// # Errors
///
/// Returns [`ManifestError::Empty`] when `text` is empty or only whitespace.
///
/// Returns [`ManifestError::Toml`] when `text` is not valid TOML, contains an
/// unknown key or value, or omits a required field; `line` is the one-based
/// line of the problem when the parser can locate it.
pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
    if text.trim().is_empty() {
        return Err(ManifestError::Empty);
    }
    toml::from_str(text).map_err(|error| ManifestError::Toml {
        message: error.message().to_owned(),
        line: error.span().map(|span| line_of(text, span.start)),
    })
}

fn line_of(text: &str, offset: usize) -> usize {
    text.bytes()
        .take(offset)
        .filter(|byte| *byte == b'\n')
        .count()
        + 1
}
