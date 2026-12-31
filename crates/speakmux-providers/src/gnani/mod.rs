//! Gnani: speech to text with Prisma and speech with Timbre, over Gnani's
//! Vachana REST API.
//!
//! Vachana does not speak the OpenAI audio format, so this adapter has code
//! of its own. A transcription is `POST <base URL>/stt/v3`, a multipart form
//! with the clip as `audio_file`. Speech is
//! `POST <base URL>/api/v1/tts/inference`, a JSON body, and the answer is the
//! audio itself; speech that is passed on while it is made is the same body
//! sent to `/api/v1/tts/sse`, whose answer is events. The key goes in the
//! `X-API-Key-ID` header. A live transcription is a WebSocket at
//! `<base URL>/stt/v3/stream` (`session.rs`). A voice is made from a recording
//! with `POST <base URL>/api/v1/tts/voice-clone/embeddings` (`clone.rs`). The
//! WebSocket of speech, the batch API and Gnani's LLM are not used.
//!
//! The fields, limits and errors are those of Gnani's pages at
//! <https://docs.gnani.ai>, read on 2026-12-21: a clip is at most 30 seconds,
//! a text at most 2,048 characters, and a key may make one request a second,
//! one at a time.

mod clone;
mod error;
#[cfg(test)]
mod live;
#[cfg(test)]
mod scrub;
mod session;
mod spoken;
mod stt;
#[cfg(test)]
mod tests;
mod tts;
mod voices;

use bytes::Bytes;
use reqwest::StatusCode;
use reqwest::header::HeaderName;
use speakmux_core::speech::{ErrorKind, KeyCheck, ProviderContext, ProviderError};
use url::Url;

use crate::pass_through::{Endpoint, KeyHeader, Native};
use crate::upstream;

/// The base URL of Gnani's Vachana API.
pub const BASE_URL: &str = "https://api.vachana.ai";

/// What an app reaches of it at `/passthrough/`. It lists no models. Voice
/// cloning is left out: the gateway asks whether the speaker agreed, which a
/// request passed through would go around.
pub(crate) const NATIVE: Native = Native {
    base_url: Some(BASE_URL),
    below: "",
    key: KeyHeader::Gnani,
    endpoints: &[
        Endpoint::post("/stt/v3"),
        Endpoint::post("/api/v1/tts/inference"),
        Endpoint::post("/api/v1/tts/sse"),
    ],
};

/// The header that carries the key.
const KEY_HEADER: HeaderName = HeaderName::from_static("x-api-key-id");

/// The region a bare language code is given, as Gnani names every language
/// it serves: `hi` becomes `hi-IN`.
const REGION: &str = "IN";

/// A provider that talks to Gnani.
pub struct Gnani {
    transcribe: Url,
    stream: Url,
    speak: Url,
    speak_events: Url,
    make_voice: Url,
    context: ProviderContext,
}

/// Builds the provider that talks to Gnani at [`BASE_URL`].
///
/// `context` holds the HTTP client and the Gnani API key.
///
/// # Errors
///
/// Returns an [`ErrorKind::InvalidRequest`] error when [`BASE_URL`] cannot be
/// read as a URL. The constant is a valid URL, and a test holds it to that,
/// so the error does not arise; it is returned because nothing in this crate
/// may panic.
pub fn provider(context: ProviderContext) -> Result<Gnani, ProviderError> {
    let base_url = Url::parse(BASE_URL).map_err(|_| {
        ProviderError::new(ErrorKind::InvalidRequest, "Gnani's base URL is not a URL")
    })?;
    Ok(provider_at(base_url, context))
}

/// Builds the Gnani provider for another base URL than [`BASE_URL`]: a local
/// server that replays answers, or one that passes requests on to Gnani and
/// keeps the answers.
///
/// `base_url` is the part of the address before `/stt/v3` and `/api/v1`. It
/// may end with a `/` or not, and a query on it is kept. The key in `context`
/// must not be empty and may hold visible ASCII characters, with spaces and
/// tabs between them; a request with any other key fails with an `Auth`
/// error and is not sent.
pub fn provider_at(base_url: Url, context: ProviderContext) -> Gnani {
    Gnani {
        transcribe: endpoint(&base_url, "stt/v3"),
        stream: endpoint(&base_url, "stt/v3/stream"),
        speak: endpoint(&base_url, "api/v1/tts/inference"),
        speak_events: endpoint(&base_url, "api/v1/tts/sse"),
        make_voice: endpoint(&base_url, "api/v1/tts/voice-clone/embeddings"),
        context,
    }
}

impl Gnani {
    /// Checks the key with a transcription request that has no clip, which
    /// transcribes nothing: Gnani's gateway checks the key before the model
    /// reads the form, so it answers 401 to a key it does not know and 422,
    /// for the missing clip, to one it knows. Gnani lists no models, so the
    /// check has no list.
    ///
    /// # Errors
    ///
    /// The error of any answer but 422, as for a request of speech: of kind
    /// `Auth` when Gnani rejected the key.
    pub async fn check_key(&self) -> Result<KeyCheck, ProviderError> {
        let form = reqwest::multipart::Form::new();
        let request = self
            .context
            .http
            .post(self.transcribe.clone())
            .multipart(form);
        match self.send(request).await {
            Ok(_) => Ok(KeyCheck::without_list()),
            Err(error) if error.status() == Some(KEY_WORKS) => Ok(KeyCheck::without_list()),
            Err(error) => Err(error),
        }
    }

    /// Sends `request` with the key in its header and reads the whole
    /// answer.
    ///
    /// # Errors
    ///
    /// Returns an `Auth` error, before anything is sent, when the key is
    /// empty or cannot be a header value, a `Timeout` or `Transport` error
    /// when no answer arrives or it cannot be read, and the error for its
    /// status when the answer is not a success.
    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Answer, ProviderError> {
        let response = self.open(request).await?;
        let json = upstream::says_json(response.headers());
        Ok(Answer {
            status: response.status().as_u16(),
            json,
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
    /// Those of [`send`](Self::send), but for a body that cannot be read.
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
        let status = response.status();
        if status.is_success() || status == StatusCode::SWITCHING_PROTOCOLS {
            return Ok(response);
        }
        let status = status.as_u16();
        let headers = response.headers().clone();
        let body = response.bytes().await.unwrap_or_default();
        Err(error::from_status(status, &headers, &body, credential))
    }
}

/// The status of Gnani's answer to a transcription with no clip from a key it
/// knows: a field is missing.
const KEY_WORKS: u16 = 422;

/// `code` as Gnani names a language: a bare code gets the region `IN` (`hi`
/// gives `hi-IN`), a code with a region keeps it, written in upper case
/// (`hi-in` gives `hi-IN`), and Hinglish, `hi-en`, stays as it is. `None`
/// for a code that is empty or only whitespace.
fn language_code(code: &str) -> Option<String> {
    let code = code.trim();
    if code.is_empty() {
        return None;
    }
    if code.eq_ignore_ascii_case("hi-en") {
        return Some("hi-en".to_owned());
    }
    Some(match code.split_once('-') {
        Some((language, region)) => {
            format!(
                "{}-{}",
                language.to_ascii_lowercase(),
                region.to_ascii_uppercase()
            )
        }
        None => format!("{}-{REGION}", code.to_ascii_lowercase()),
    })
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
    /// Whether the answer says its body is JSON.
    json: bool,
    body: Bytes,
}
