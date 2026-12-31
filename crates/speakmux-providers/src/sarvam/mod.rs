//! Sarvam: speech to text with Saaras and speech with Bulbul, over Sarvam's
//! REST API.
//!
//! Sarvam does not speak the OpenAI audio format, so this adapter has code of
//! its own. A transcription is `POST <base URL>/speech-to-text`, a multipart
//! form with the clip as `file`. Speech is `POST <base URL>/text-to-speech`, a
//! JSON body, and the answer is JSON with the audio in base64; speech that is
//! passed on while it is made is the same body sent to
//! `/text-to-speech/stream`, whose answer is the audio itself. The key goes in
//! the `api-subscription-key` header. The batch API, the WebSockets, voice
//! cloning and Sarvam's translation and chat are not used.
//!
//! The fields, limits and errors are those of Sarvam's pages at
//! <https://docs.sarvam.ai> and of its own Python library, `sarvamai` 0.1.52,
//! both read on 2026-12-31. No call has been made to Sarvam itself yet: the
//! live tests (`live.rs`) are written and wait for a key.

mod error;
#[cfg(test)]
mod live;
#[cfg(test)]
mod scrub;
mod stt;
#[cfg(test)]
mod tests;
mod tts;
mod voices;

use reqwest::header::HeaderName;
use speakmux_core::speech::{ErrorKind, KeyCheck, ProviderContext, ProviderError};
use url::Url;

use crate::pass_through::{Endpoint, KeyHeader, Native};
use crate::upstream;

/// The base URL of Sarvam's API.
pub const BASE_URL: &str = "https://api.sarvam.ai";

/// What an app reaches of it at `/passthrough/`. It lists no models.
pub(crate) const NATIVE: Native = Native {
    base_url: Some(BASE_URL),
    below: "",
    key: KeyHeader::Sarvam,
    endpoints: &[
        Endpoint::post("/speech-to-text"),
        Endpoint::post("/text-to-speech"),
        Endpoint::post("/text-to-speech/stream"),
    ],
};

/// The header that carries the key.
const KEY_HEADER: HeaderName = HeaderName::from_static("api-subscription-key");

/// The region of every language Sarvam names.
const REGION: &str = "IN";

/// Odia in ISO 639-1, which speakmux uses, and as Sarvam writes it.
const ODIA: (&str, &str) = ("or", "od");

/// A provider that talks to Sarvam.
pub struct Sarvam {
    transcribe: Url,
    speak: Url,
    speak_stream: Url,
    dictionaries: Url,
    context: ProviderContext,
}

/// Builds the provider that talks to Sarvam at [`BASE_URL`].
///
/// `context` holds the HTTP client and the Sarvam API key.
///
/// # Errors
///
/// Returns an [`ErrorKind::InvalidRequest`] error when [`BASE_URL`] cannot be
/// read as a URL. The constant is a valid URL, and a test holds it to that,
/// so the error does not arise; it is returned because nothing in this crate
/// may panic.
pub fn provider(context: ProviderContext) -> Result<Sarvam, ProviderError> {
    let base_url = Url::parse(BASE_URL).map_err(|_| {
        ProviderError::new(ErrorKind::InvalidRequest, "Sarvam's base URL is not a URL")
    })?;
    Ok(provider_at(base_url, context))
}

/// Builds the Sarvam provider for another base URL than [`BASE_URL`]: a local
/// server that replays answers, or one that passes requests on to Sarvam and
/// keeps the answers.
///
/// `base_url` is the part of the address before `/speech-to-text`. It may end
/// with a `/` or not, and a query on it is kept. The key in `context` must not
/// be empty and may hold visible ASCII characters, with spaces and tabs
/// between them; a request with any other key fails with an `Auth` error and
/// is not sent.
pub fn provider_at(base_url: Url, context: ProviderContext) -> Sarvam {
    Sarvam {
        transcribe: endpoint(&base_url, "speech-to-text"),
        speak: endpoint(&base_url, "text-to-speech"),
        speak_stream: endpoint(&base_url, "text-to-speech/stream"),
        dictionaries: endpoint(&base_url, "text-to-speech/pronunciation-dictionary"),
        context,
    }
}

impl Sarvam {
    /// Checks the key by asking for the account's pronunciation dictionaries,
    /// which belong to a key and cost nothing to list. Sarvam lists no speech
    /// models, so the check has no list.
    ///
    /// # Errors
    ///
    /// The error of the answer, as for a request of speech: of kind `Auth`
    /// when Sarvam rejected the key.
    pub async fn check_key(&self) -> Result<KeyCheck, ProviderError> {
        let request = self.context.http.get(self.dictionaries.clone());
        self.open(request).await.map(|_| KeyCheck::without_list())
    }

    /// Sends `request` with the key in its header and reads the whole answer.
    ///
    /// # Errors
    ///
    /// Those of [`open`](Self::open), and `Timeout` or `Transport` when the
    /// body cannot be read.
    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Answer, ProviderError> {
        let response = self.open(request).await?;
        Ok(Answer {
            status: response.status().as_u16(),
            body: response
                .bytes()
                .await
                .map_err(|failure| upstream::from_send(&failure))?,
        })
    }

    /// Sends `request` with the key and gives the answer once its headers
    /// have arrived, with the body still to read.
    ///
    /// # Errors
    ///
    /// Returns an `Auth` error, before anything is sent, when the key is empty
    /// or cannot be a header value, a `Timeout` or `Transport` error when no
    /// answer arrives, and the error for its status when the answer is not a
    /// success.
    async fn open(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, ProviderError> {
        let credential = self.context.credential.expose();
        let key = upstream::header_value("", credential)?;
        let response = request
            .header(KEY_HEADER, key)
            .send()
            .await
            .map_err(|failure| upstream::from_send(&failure))?;
        if response.status().is_success() {
            return Ok(response);
        }
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = response.bytes().await.unwrap_or_default();
        Err(error::from_status(status, &headers, &body, credential))
    }
}

/// `code` as Sarvam names a language: its first part with the region `IN`,
/// the only one Sarvam has (`hi`, `hi-IN` and `hi-in` give `hi-IN`, `en-US`
/// gives `en-IN`), and Odia as `od-IN`. `None` for a code that is empty or
/// only whitespace.
fn language_code(code: &str) -> Option<String> {
    let language = first_part(code)?;
    let language = if language == ODIA.0 {
        ODIA.1
    } else {
        &language
    };
    Some(format!("{language}-{REGION}"))
}

/// The language of an answer as speakmux names it: Sarvam's own code, but
/// Odia as `or-IN`. `None` when Sarvam named none.
fn answered_language(code: &str) -> Option<String> {
    let code = code.trim();
    match first_part(code)? {
        language if language == ODIA.1 => Some(format!("{}-{REGION}", ODIA.0)),
        _ => Some(code.to_owned()),
    }
}

/// The part of `code` before its first `-`, in lower case; `None` when there
/// is nothing in it.
fn first_part(code: &str) -> Option<String> {
    let language = code.trim().split('-').next()?;
    (!language.is_empty()).then(|| language.to_ascii_lowercase())
}

/// `base_url` with `rest` added to its path, whether or not that path ends
/// with a `/`.
fn endpoint(base_url: &Url, rest: &str) -> Url {
    let mut url = base_url.clone();
    let base = base_url.path().trim_end_matches('/');
    url.set_path(&format!("{base}/{rest}"));
    url
}

/// A successful answer, read to its end.
struct Answer {
    status: u16,
    body: bytes::Bytes,
}
