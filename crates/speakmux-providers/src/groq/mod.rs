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

use std::collections::BTreeMap;

use speakmux_core::speech::{AudioFormat, ErrorKind, ProviderContext, ProviderError, Voice};
use url::Url;

use crate::openai_compatible::{Capability, OpenAiCompatible, VendorOptions};
use crate::pass_through::{Endpoint, KeyHeader, Native};

/// The base URL of Groq's OpenAI-compatible API.
pub const BASE_URL: &str = "https://api.groq.com/openai/v1";

/// What an app reaches of it at `/passthrough/`.
pub(crate) const NATIVE: Native = Native {
    base_url: Some(BASE_URL),
    below: "/openai/v1",
    key: KeyHeader::Bearer,
    endpoints: &[
        Endpoint::get("/openai/v1/models"),
        Endpoint::get("/openai/v1/models/{id}"),
        Endpoint::post("/openai/v1/audio/transcriptions"),
        Endpoint::post("/openai/v1/audio/translations"),
        Endpoint::post("/openai/v1/audio/speech"),
    ],
};

/// Groq's English speech model.
const ENGLISH_MODEL: &str = "canopylabs/orpheus-v1-english";

/// Groq's Arabic speech model, in the Saudi dialect.
const ARABIC_MODEL: &str = "canopylabs/orpheus-arabic-saudi";

/// The voices of [`ENGLISH_MODEL`], as Groq's documentation lists them: the
/// id to send and a name to show.
const ENGLISH_VOICES: [(&str, &str); 6] = [
    ("autumn", "Autumn"),
    ("diana", "Diana"),
    ("hannah", "Hannah"),
    ("austin", "Austin"),
    ("daniel", "Daniel"),
    ("troy", "Troy"),
];

/// The voices of [`ARABIC_MODEL`], from the same page.
const ARABIC_VOICES: [(&str, &str); 6] = [
    ("abdullah", "Abdullah"),
    ("fahad", "Fahad"),
    ("sultan", "Sultan"),
    ("lulwa", "Lulwa"),
    ("noura", "Noura"),
    ("aisha", "Aisha"),
];

/// One of every output format a request can ask for. PCM is here once, at
/// one rate: [`lacking`] treats PCM alike at every rate.
const OUTPUT_FORMATS: [AudioFormat; 8] = [
    AudioFormat::Wav,
    AudioFormat::Mp3,
    AudioFormat::Flac,
    AudioFormat::Ogg,
    AudioFormat::Opus,
    AudioFormat::Webm,
    AudioFormat::M4a,
    AudioFormat::Pcm16 {
        sample_rate: 24_000,
    },
];

/// The capability Groq lacks for audio in `format`, or `None` for WAV, the
/// one format it returns. PCM is lacking at every sample rate, as
/// [`Capability::FormatPcm`] stands for PCM at any rate.
///
/// The match has no arm for "any other format", so a format that is added to
/// [`AudioFormat`] does not compile here until it is given an answer. Add it
/// to [`OUTPUT_FORMATS`] as well: the refused set and its test are both made
/// from that list and this function.
const fn lacking(format: AudioFormat) -> Option<Capability> {
    match format {
        AudioFormat::Wav => None,
        AudioFormat::Mp3 => Some(Capability::FormatMp3),
        AudioFormat::Flac => Some(Capability::FormatFlac),
        AudioFormat::Ogg => Some(Capability::FormatOgg),
        AudioFormat::Opus => Some(Capability::FormatOpus),
        AudioFormat::Webm => Some(Capability::FormatWebm),
        AudioFormat::M4a => Some(Capability::FormatM4a),
        AudioFormat::Pcm16 { .. } => Some(Capability::FormatPcm),
    }
}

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
/// Each Orpheus model has its own voices, marked with the language of the
/// model. Groq rejects a voice of the other model, so the two lists are kept
/// apart.
///
/// WAV is the only output format. On 2026-12-11 Groq answered a request for
/// MP3, for Opus and for PCM with status 400 and the message
/// `response_format must be one of [wav]`, and its Orpheus page says the
/// same. FLAC, Ogg, WebM and MPEG-4 audio were not sent to Groq: they are
/// refused on the strength of that message and that page. So every format
/// [`lacking`] names a capability for is refused here and nothing is sent.
/// The PCM rate is the adapter's default and is never used, because PCM is
/// refused.
///
/// A speaking speed is refused too, for another reason: Groq accepted it and
/// ignored it. On 2026-12-11 a request to the English model with a speed of
/// 1.25, and one with 2.0, came back with status 200 and audio as long as
/// the audio without a speed. That was a one-off check: no test repeats the
/// call, and the Arabic model was not checked. A request that sets a speed
/// other than 1.0 is therefore refused, for either model, and nothing is
/// sent, so that a caller is not handed speech at a pace it did not ask for.
/// A speed of 1.0 asks for nothing and is sent without the field.
///
/// Instructions on how to speak are not sent: Groq's Orpheus page documents
/// no such field (its models take directions written in the text instead).
/// A request that sets them is still spoken, and the speech lists them as
/// ignored.
fn options() -> VendorOptions {
    let voices = |listed: [(&str, &str); 6], language: &str| {
        listed
            .map(|(id, name)| Voice {
                id: id.to_owned(),
                name: name.to_owned(),
                languages: vec![language.to_owned()],
            })
            .to_vec()
    };
    VendorOptions {
        voices: BTreeMap::from([
            (ENGLISH_MODEL.to_owned(), voices(ENGLISH_VOICES, "en")),
            (ARABIC_MODEL.to_owned(), voices(ARABIC_VOICES, "ar")),
        ]),
        unsupported: OUTPUT_FORMATS
            .into_iter()
            .filter_map(lacking)
            .chain([Capability::Speed, Capability::Instructions])
            .collect(),
        ..VendorOptions::default()
    }
}
