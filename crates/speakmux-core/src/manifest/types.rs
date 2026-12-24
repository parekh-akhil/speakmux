//! Typed representation of a `provider.toml` manifest.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::price::{Price, PriceChange};

pub use jiff::civil::Date;

/// A provider manifest: what a provider is and which capabilities it supports.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Manifest schema version.
    pub schema: u32,
    /// Stable provider identifier.
    pub id: String,
    /// Human-readable provider name.
    pub name: String,
    /// Provider homepage URL.
    pub homepage: String,
    /// Provider API documentation URL.
    pub docs: String,
    /// Provider terms-of-service URL.
    pub terms: String,
    /// How requests to the provider are authenticated.
    pub auth: Auth,
    /// GitHub issue tracking this provider, if any.
    #[serde(default)]
    pub tracking_issue: Option<u32>,
    /// Speech-to-text capabilities, or the reason the provider has none.
    ///
    /// Optional for parsing; validation requires the section.
    #[serde(default)]
    pub stt: Option<Section>,
    /// Text-to-speech capabilities, or the reason the provider has none.
    ///
    /// Optional for parsing; validation requires the section.
    #[serde(default)]
    pub tts: Option<Section>,
    /// Capabilities shared by every modality.
    pub common: Section,
    /// Models the provider exposes.
    #[serde(default)]
    pub models: Vec<Model>,
}

/// A group of capabilities, keyed by capability name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// Capability entries by name.
    #[serde(default)]
    pub capabilities: BTreeMap<String, Capability>,
    /// Why the provider does not offer this side, instead of capabilities.
    #[serde(default)]
    pub unsupported_reason: Option<String>,
}

/// Support level of one capability.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capability {
    /// How far the capability is implemented.
    pub status: Status,
    /// Free-text explanation, typically for partial or planned work.
    #[serde(default)]
    pub note: Option<String>,
    /// Date the capability was last verified against the live provider.
    #[serde(default)]
    pub live_verified: Option<Date>,
}

/// Implementation state of a capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Fully implemented.
    Done,
    /// Implemented with known gaps.
    Partial,
    /// Not yet implemented but intended.
    Planned,
    /// Not supported and not planned.
    Unsupported,
}

/// Authentication scheme a provider requires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Auth {
    /// No authentication.
    None,
    /// `Authorization: Bearer <token>`.
    Bearer,
    /// An API key in a custom header.
    HeaderKey,
    /// `Authorization: Token <key>`, the form Deepgram uses.
    Token,
    /// HTTP basic authentication.
    Basic,
    /// Request signing.
    Signed,
    /// A long-lived credential exchanged for a short-lived token.
    TokenExchange,
}

/// A model offered by a provider.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    /// Provider's model identifier.
    pub id: String,
    /// Whether the model transcribes or synthesises speech.
    pub kind: Kind,
    /// Pricing tier grouping.
    pub group: Group,
    /// Short label shown next to the model, such as a credit offer.
    #[serde(default)]
    pub badge: Option<String>,
    /// Supported language codes.
    #[serde(default)]
    pub languages: Vec<String>,
    /// Date of the model's last passing live call; absent means untested.
    #[serde(default)]
    pub live_verified: Option<Date>,
    /// Capabilities this model supports less well than the provider does.
    ///
    /// Each entry lowers the provider's status for this model only.
    #[serde(default)]
    pub capabilities: BTreeMap<String, Capability>,
    /// Longest audio clip accepted, in seconds.
    #[serde(default)]
    pub max_clip_seconds: Option<u32>,
    /// Largest request body accepted, in bytes.
    #[serde(default)]
    pub max_bytes: Option<u64>,
    /// Longest text accepted, in characters.
    #[serde(default)]
    pub max_chars: Option<u32>,
    /// Accepted audio input formats.
    #[serde(default)]
    pub input_formats: Vec<String>,
    /// Produced audio output formats.
    #[serde(default)]
    pub output_formats: Vec<String>,
    /// Published price, if known.
    #[serde(default)]
    pub price: Option<Price>,
    /// Later prices, each from its `from` day on.
    #[serde(default)]
    pub price_changes: Vec<PriceChange>,
    /// Published price of a live transcription, when it is not that of a
    /// clip.
    #[serde(default)]
    pub live_price: Option<Price>,
    /// The same for a session that names no language, when that costs more.
    #[serde(default)]
    pub live_price_any_language: Option<Price>,
}

impl Model {
    /// The price in force on `day`: the latest of `price_changes` whose
    /// `from` is on or before `day`, or else `price`. `None` when the model
    /// has no price.
    #[must_use]
    pub fn price_on(&self, day: Date) -> Option<&Price> {
        self.price_changes
            .iter()
            .filter(|change| change.from <= day)
            .max_by_key(|change| change.from)
            .map(|change| &change.price)
            .or(self.price.as_ref())
    }

    /// The price of a live transcription on `day`: `live_price`, or
    /// `live_price_any_language` when the session `names_language` not, and
    /// that of a clip for a model that lists neither.
    #[must_use]
    pub fn live_price_on(&self, day: Date, names_language: bool) -> Option<&Price> {
        let any = self.live_price_any_language.as_ref();
        any.filter(|_| !names_language)
            .or(self.live_price.as_ref())
            .or_else(|| self.price_on(day))
    }
}

/// Direction of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Speech to text.
    Stt,
    /// Text to speech.
    Tts,
}

/// Pricing tier of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    /// Free tier.
    Free,
    /// Paid tier.
    Paid,
}
