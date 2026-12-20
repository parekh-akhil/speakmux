//! Typed representation of a `provider.toml` manifest.

use std::collections::BTreeMap;

use serde::Deserialize;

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

/// A published price and the date it was observed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    /// Price per `unit`.
    pub amount: f64,
    /// Currency and quantity the amount is quoted in.
    pub unit: PriceUnit,
    /// Date the price was read from the provider.
    pub as_of: Date,
    /// The `https://` address of the page the price was read from.
    pub source: String,
}

impl Price {
    /// The cost in US dollars of `audio_seconds` of audio, for a price per
    /// audio hour, or of `characters`, for a price per million characters.
    /// `None` for a price in another currency, or when the quantity its unit
    /// counts is not given.
    #[must_use]
    pub fn usd(&self, audio_seconds: Option<f64>, characters: Option<u64>) -> Option<f64> {
        match self.unit {
            PriceUnit::UsdPerAudioHour => {
                audio_seconds.map(|seconds| seconds.max(0.0) / 3_600.0 * self.amount)
            }
            // A count of characters is far below 2^52, so it converts exactly.
            #[allow(clippy::cast_precision_loss)]
            PriceUnit::UsdPerMillionChars => {
                characters.map(|count| count as f64 / 1_000_000.0 * self.amount)
            }
            PriceUnit::InrPerAudioHour | PriceUnit::InrPerMillionChars => None,
        }
    }
}

/// Currency and quantity a price is quoted per.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceUnit {
    /// US dollars per hour of audio.
    UsdPerAudioHour,
    /// US dollars per million characters.
    UsdPerMillionChars,
    /// Indian rupees per hour of audio.
    InrPerAudioHour,
    /// Indian rupees per million characters.
    InrPerMillionChars,
}
