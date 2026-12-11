//! Groq: Whisper speech to text and Orpheus text to speech.
//!
//! Groq serves both in the OpenAI audio format, so this module only builds
//! the shared adapter in [`openai_compatible`](crate::openai_compatible) with
//! Groq's base URL and options. The manifest beside it says which
//! capabilities were checked against Groq's own answers.

#[cfg(test)]
mod live;
#[cfg(test)]
mod scrub;
#[cfg(test)]
mod tests;

use speakmux_core::speech::{ErrorKind, ProviderContext, ProviderError, Voice};
use url::Url;

use crate::openai_compatible::{OpenAiCompatible, VendorOptions};

/// The base URL of Groq's OpenAI-compatible API.
pub const BASE_URL: &str = "https://api.groq.com/openai/v1";

/// The voices of `canopylabs/orpheus-v1-english`, as Groq's documentation
/// lists them: the id to send and a name to show.
const ENGLISH_VOICES: [(&str, &str); 6] = [
    ("autumn", "Autumn"),
    ("diana", "Diana"),
    ("hannah", "Hannah"),
    ("austin", "Austin"),
    ("daniel", "Daniel"),
    ("troy", "Troy"),
];

/// The voices of `canopylabs/orpheus-arabic-saudi`, from the same page.
const ARABIC_VOICES: [(&str, &str); 6] = [
    ("abdullah", "Abdullah"),
    ("fahad", "Fahad"),
    ("sultan", "Sultan"),
    ("lulwa", "Lulwa"),
    ("noura", "Noura"),
    ("aisha", "Aisha"),
];

/// Builds the provider that talks to Groq at [`BASE_URL`].
///
/// `context` holds the HTTP client and the Groq API key.
///
/// # Errors
///
/// Returns an [`ErrorKind::InvalidRequest`] error when [`BASE_URL`] cannot be
/// read as a URL. The constant is a valid URL, and a test holds it to that,
/// so the error does not arise; it is returned because nothing in this crate
/// may panic.
pub fn provider(context: ProviderContext) -> Result<OpenAiCompatible, ProviderError> {
    let base_url = Url::parse(BASE_URL).map_err(|_| {
        ProviderError::new(ErrorKind::InvalidRequest, "Groq's base URL is not a URL")
    })?;
    Ok(provider_at(base_url, context))
}

/// Builds the Groq provider for another base URL than [`BASE_URL`]: a local
/// server that replays recorded answers, or one that passes requests on to
/// Groq and keeps the answers. The options are the ones [`provider`] uses.
pub fn provider_at(base_url: Url, context: ProviderContext) -> OpenAiCompatible {
    OpenAiCompatible::new(base_url, context, options())
}

/// How Groq differs from the full OpenAI audio format.
///
/// The voice list holds the voices of both Orpheus models, each with the
/// language of its model, because the adapter keeps one list for every
/// model.
///
/// Nothing is listed as unsupported and the PCM rate is the adapter's
/// default: no speech request has been answered by Groq yet, so every
/// request is sent and Groq decides.
fn options() -> VendorOptions {
    let voices = |listed: [(&str, &str); 6], language: &str| {
        listed.map(|(id, name)| Voice {
            id: id.to_owned(),
            name: name.to_owned(),
            languages: vec![language.to_owned()],
        })
    };
    VendorOptions {
        voices: [voices(ENGLISH_VOICES, "en"), voices(ARABIC_VOICES, "ar")].concat(),
        ..VendorOptions::default()
    }
}
