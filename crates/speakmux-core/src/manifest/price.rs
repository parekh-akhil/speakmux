//! Prices in a manifest, and the estimate of what one request cost.
//!
//! A [`Price`] is a flat rate per audio hour or per million characters, in
//! dollars or rupees, or a set of rates per million tokens. A rate per audio
//! hour may bill a short request as a longer one (`min_billed_seconds`) and
//! cost more when the request has a prompt (`prompt_addon`). A model may list
//! later prices ([`PriceChange`]), each from its day on.
//!
//! [`Price::estimate`] turns what a request used ([`Billed`]) into dollars.

use serde::Deserialize;

use super::types::{Date, Kind};
use crate::speech::Tokens;

/// Audio tokens a second, as Google counts them for Gemini's speech models.
pub const AUDIO_TOKENS_PER_SECOND: f64 = 25.0;

/// Text tokens a minute of transcript, Google's figure for Gemini's
/// transcription models.
pub const TRANSCRIPT_TOKENS_PER_MINUTE: f64 = 175.0;

/// Characters of text to one token: a rough rule for the text a synthesis
/// reads, used only when the provider reported no count.
pub const CHARACTERS_PER_TOKEN: f64 = 4.0;

/// A published price and the date it was observed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    /// Price per `unit`; 0 and left out for a price per token, which gives
    /// its rates in `tokens`.
    #[serde(default)]
    pub amount: f64,
    /// Currency and quantity the amount is quoted in.
    pub unit: PriceUnit,
    /// The rates of a price per million tokens.
    #[serde(default)]
    pub tokens: Option<TokenRates>,
    /// For a price per audio hour: a request shorter than this many seconds
    /// is billed as this long.
    #[serde(default)]
    pub min_billed_seconds: Option<u32>,
    /// For a price per audio hour: what an hour costs more, in the price's
    /// currency, when the request has a prompt.
    #[serde(default)]
    pub prompt_addon: Option<f64>,
    /// Date the price was read from the provider.
    pub as_of: Date,
    /// The `https://` address of the page the price was read from.
    pub source: String,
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
    /// US dollars per million tokens, at the rates of [`Price::tokens`].
    UsdPerMillionTokens,
}

impl PriceUnit {
    /// Whether the unit is in Indian rupees.
    #[must_use]
    pub fn in_rupees(self) -> bool {
        matches!(self, Self::InrPerAudioHour | Self::InrPerMillionChars)
    }
}

/// The rates of a price per million tokens, by direction and kind. A kind
/// with no rate costs nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenRates {
    /// Per million tokens of audio read.
    #[serde(default)]
    pub audio_in: Option<f64>,
    /// Per million tokens of text read.
    #[serde(default)]
    pub text_in: Option<f64>,
    /// Per million tokens of audio written.
    #[serde(default)]
    pub audio_out: Option<f64>,
    /// Per million tokens of text written.
    #[serde(default)]
    pub text_out: Option<f64>,
}

impl TokenRates {
    /// Every rate with its name as the manifest writes it, the ones set only.
    #[must_use]
    pub fn listed(&self) -> Vec<(&'static str, f64)> {
        [
            ("audio_in", self.audio_in),
            ("text_in", self.text_in),
            ("audio_out", self.audio_out),
            ("text_out", self.text_out),
        ]
        .into_iter()
        .filter_map(|(name, rate)| rate.map(|rate| (name, rate)))
        .collect()
    }

    /// What `tokens` cost at these rates.
    // A count of tokens is far below 2^52, so it converts exactly.
    #[allow(clippy::cast_precision_loss)]
    fn cost(&self, tokens: &Tokens) -> f64 {
        let part = |count: u64, rate: Option<f64>| count as f64 / 1_000_000.0 * rate.unwrap_or(0.0);
        part(tokens.audio_in, self.audio_in)
            + part(tokens.text_in, self.text_in)
            + part(tokens.audio_out, self.audio_out)
            + part(tokens.text_out, self.text_out)
    }
}

/// A later price of a model, in force from `from` on.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceChange {
    /// The first day, in UTC, the price applies to.
    pub from: Date,
    /// The price.
    pub price: Price,
}

/// What one request used, as far as the gateway knows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Billed {
    /// Which way the request went.
    pub kind: Kind,
    /// The length of the audio: the clip of a transcription, the speech of
    /// a synthesis.
    pub audio_seconds: Option<f64>,
    /// The characters of the text of a synthesis.
    pub characters: Option<u64>,
    /// The tokens the provider reported.
    pub tokens: Option<Tokens>,
    /// Whether the request had a prompt.
    pub prompted: bool,
}

/// How an estimate was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    /// From the length of the audio or the text, at a flat rate.
    Length,
    /// From the tokens the provider reported.
    Tokens,
    /// From tokens worked out from the length, because the provider
    /// reported none.
    TokensFromLength,
}

impl Basis {
    /// The name the usage log keeps.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::Tokens => "tokens",
            Self::TokensFromLength => "tokens_from_length",
        }
    }
}

/// The estimated cost of one request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    /// The cost in US dollars.
    pub usd: f64,
    /// How it was made.
    pub basis: Basis,
    /// The rupees to a dollar it was converted at, for a price in rupees.
    pub inr_per_usd: Option<f64>,
}

impl Price {
    /// The estimated cost of what `billed` used, in US dollars; a price in
    /// rupees is converted at `inr_per_usd`.
    ///
    /// - A price per audio hour needs the length of the audio. A request
    ///   shorter than `min_billed_seconds` is billed as that long, and
    ///   `prompt_addon` is added to the rate when the request had a prompt.
    /// - A price per million characters needs the characters.
    /// - A price per million tokens uses the tokens the provider reported,
    ///   and otherwise works them out from the length: for a transcription,
    ///   [`AUDIO_TOKENS_PER_SECOND`] of the clip read and
    ///   [`TRANSCRIPT_TOKENS_PER_MINUTE`] written; for a synthesis,
    ///   [`AUDIO_TOKENS_PER_SECOND`] of the speech written and a token read
    ///   for every [`CHARACTERS_PER_TOKEN`] characters.
    ///
    /// `None` when what the price counts is not known, a price per token has
    /// no rates, or a price in rupees meets a rate that is not above 0.
    #[must_use]
    pub fn estimate(&self, billed: &Billed, inr_per_usd: f64) -> Option<Estimate> {
        let (amount, basis) = match self.unit {
            PriceUnit::UsdPerAudioHour | PriceUnit::InrPerAudioHour => {
                (self.per_hour(billed)?, Basis::Length)
            }
            PriceUnit::UsdPerMillionChars | PriceUnit::InrPerMillionChars => {
                (per_million(billed.characters?, self.amount), Basis::Length)
            }
            PriceUnit::UsdPerMillionTokens => self.per_tokens(billed)?,
        };
        if !self.unit.in_rupees() {
            return Some(Estimate {
                usd: amount,
                basis,
                inr_per_usd: None,
            });
        }
        (inr_per_usd.is_finite() && inr_per_usd > 0.0).then_some(Estimate {
            usd: amount / inr_per_usd,
            basis,
            inr_per_usd: Some(inr_per_usd),
        })
    }

    fn per_hour(&self, billed: &Billed) -> Option<f64> {
        let seconds = billed.audio_seconds.filter(|seconds| seconds.is_finite())?;
        let least = f64::from(self.min_billed_seconds.unwrap_or(0));
        let addon = if billed.prompted {
            self.prompt_addon.unwrap_or(0.0)
        } else {
            0.0
        };
        Some(seconds.max(least) / 3_600.0 * (self.amount + addon))
    }

    fn per_tokens(&self, billed: &Billed) -> Option<(f64, Basis)> {
        let rates = self.tokens?;
        if let Some(tokens) = billed.tokens {
            return Some((rates.cost(&tokens), Basis::Tokens));
        }
        let tokens = from_length(billed)?;
        Some((rates.cost(&tokens), Basis::TokensFromLength))
    }
}

/// The cost of `count` at `rate` per million.
// A count of characters is far below 2^52, so it converts exactly.
#[allow(clippy::cast_precision_loss)]
fn per_million(count: u64, rate: f64) -> f64 {
    count as f64 / 1_000_000.0 * rate
}

/// The tokens of `billed` worked out from its length, as
/// [`Price::estimate`] says.
// The counts are rounded up and far below 2^52; a negative length counts 0.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn from_length(billed: &Billed) -> Option<Tokens> {
    let seconds = billed
        .audio_seconds
        .filter(|seconds| seconds.is_finite())?
        .max(0.0);
    let audio = (seconds * AUDIO_TOKENS_PER_SECOND).ceil() as u64;
    Some(match billed.kind {
        Kind::Stt => Tokens {
            audio_in: audio,
            text_out: (seconds / 60.0 * TRANSCRIPT_TOKENS_PER_MINUTE).ceil() as u64,
            ..Tokens::default()
        },
        Kind::Tts => Tokens {
            text_in: (billed.characters.unwrap_or(0) as f64 / CHARACTERS_PER_TOKEN).ceil() as u64,
            audio_out: audio,
            ..Tokens::default()
        },
    })
}

#[cfg(test)]
#[path = "price_tests.rs"]
mod tests;
