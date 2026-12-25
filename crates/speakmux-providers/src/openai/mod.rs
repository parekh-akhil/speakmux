//! OpenAI: speech to text with `gpt-transcribe`, and live with
//! `gpt-live-transcribe`.
//!
//! OpenAI's transcription endpoint is the OpenAI audio format itself, so this
//! module only builds the shared adapter in
//! [`openai_compatible`](crate::openai_compatible) with OpenAI's base URL and
//! options. The manifest beside it says which capabilities were checked
//! against OpenAI's own answers.
//!
//! The provider serves speech to text only. OpenAI's speech endpoint,
//! `POST /v1/audio/speech`, and all three of its models shut down on
//! 2027-01-06; the registry builds this provider for speech to text, so a
//! speech chain cannot name it.

pub mod costs;
#[cfg(test)]
mod live;
#[cfg(test)]
mod scrub;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::time::Duration;

use speakmux_core::speech::{ErrorKind, ProviderContext, ProviderError};
use url::Url;

use crate::openai_compatible::{Capability, OpenAiCompatible, VendorOptions};
use crate::pass_through::{Endpoint, KeyHeader, Native};

/// The base URL of OpenAI's API.
pub const BASE_URL: &str = "https://api.openai.com/v1";

/// What an app reaches of it at `/passthrough/`.
pub(crate) const NATIVE: Native = Native {
    base_url: Some(BASE_URL),
    below: "/v1",
    key: KeyHeader::Bearer,
    endpoints: &[
        Endpoint::get("/v1/models"),
        Endpoint::get("/v1/models/{id}"),
        Endpoint::post("/v1/audio/transcriptions"),
        Endpoint::post("/v1/audio/translations"),
        Endpoint::post("/v1/audio/speech"),
    ],
};

/// Builds the provider that talks to OpenAI at [`BASE_URL`].
///
/// `context` holds the HTTP client and the OpenAI API key.
///
/// # Errors
///
/// Returns an [`ErrorKind::InvalidRequest`] error when [`BASE_URL`] cannot be
/// read as a URL. The constant is a valid URL, and a test holds it to that,
/// so the error does not arise; it is returned because nothing in this crate
/// may panic.
pub fn provider(context: ProviderContext) -> Result<OpenAiCompatible, ProviderError> {
    let base_url = Url::parse(BASE_URL).map_err(|_| {
        ProviderError::new(ErrorKind::InvalidRequest, "OpenAI's base URL is not a URL")
    })?;
    Ok(provider_at(base_url, context))
}

/// Builds the OpenAI provider for another base URL than [`BASE_URL`]: a
/// local server that replays recorded answers, or one that passes requests
/// on to OpenAI and keeps the answers. The options are the ones [`provider`]
/// uses.
pub fn provider_at(base_url: Url, context: ProviderContext) -> OpenAiCompatible {
    OpenAiCompatible::new(base_url, context, options())
}

/// How `gpt-transcribe` differs from the full OpenAI audio format, as
/// OpenAI's API reference, read on 2026-12-21, states it.
///
/// The language hint is a list: `gpt-transcribe` takes `languages` in place
/// of `language`, and the reference asks that the two are not sent together.
///
/// Segment and word timings are refused before anything is sent. The model
/// answers in `json` only, and `timestamp_granularities[]` is for
/// `whisper-1` only, which shuts down on 2027-02-26. A chain that asks for
/// timings moves on to a provider that has them.
fn options() -> VendorOptions {
    VendorOptions {
        unsupported: BTreeSet::from([Capability::Segments, Capability::WordTimestamps]),
        language_as_list: true,
        realtime: true,
        live_lasts: Some(Duration::from_secs(3_600)),
        streams_text: true,
        ..VendorOptions::default()
    }
}
