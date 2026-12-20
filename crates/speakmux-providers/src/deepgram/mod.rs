//! Deepgram: Nova-3 speech to text and Aura-2 speech, over Deepgram's own
//! REST API.
//!
//! Deepgram does not speak the OpenAI audio format, so this adapter has code
//! of its own. A transcription is `POST <base URL>/listen`, with the clip as
//! the raw request body, its media type as `Content-Type`, and every option
//! in the query. Speech is `POST <base URL>/speak`, with `{"text": ...}` as a
//! JSON body and every option in the query. The key goes as
//! `Authorization: Token <key>`. Streaming and callbacks are not used.
//!
//! Deepgram's query holds the terms of a prompt, so no error of this module
//! repeats a URL: a failed send is reported in fixed words, as for every
//! HTTP adapter of this crate.

mod error;
#[cfg(test)]
mod live;
#[cfg(test)]
mod scrub;
mod stt;
#[cfg(test)]
mod tests;
mod transcript;
mod tts;
mod voices;

use bytes::Bytes;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use speakmux_core::speech::{ErrorKind, ProviderContext, ProviderError};
use url::Url;

use crate::upstream;

/// The base URL of Deepgram's API.
pub const BASE_URL: &str = "https://api.deepgram.com/v1";

/// What goes before the key in the `Authorization` header.
const AUTH_SCHEME: &str = "Token ";

/// A provider that talks to Deepgram.
pub struct Deepgram {
    listen: Url,
    speak: Url,
    projects: Url,
    context: ProviderContext,
}

/// Builds the provider that talks to Deepgram at [`BASE_URL`].
///
/// `context` holds the HTTP client and the Deepgram API key.
///
/// # Errors
///
/// Returns an [`ErrorKind::InvalidRequest`] error when [`BASE_URL`] cannot be
/// read as a URL. The constant is a valid URL, and a test holds it to that,
/// so the error does not arise; it is returned because nothing in this crate
/// may panic.
pub fn provider(context: ProviderContext) -> Result<Deepgram, ProviderError> {
    let base_url = Url::parse(BASE_URL).map_err(|_| {
        ProviderError::new(
            ErrorKind::InvalidRequest,
            "Deepgram's base URL is not a URL",
        )
    })?;
    Ok(provider_at(base_url, context))
}

/// Builds the Deepgram provider for another base URL than [`BASE_URL`]: a
/// local server that replays answers, or one that passes requests on to
/// Deepgram and keeps the answers.
///
/// `base_url` is the part of the address before `/listen` and `/speak`. It may end with a
/// `/` or not, and a query on it is kept on every request, before the
/// request's own options. The key in `context` must not be empty and may hold
/// visible ASCII characters, with spaces and tabs between them; a request
/// with any other key fails with an `Auth` error and is not sent.
pub fn provider_at(base_url: Url, context: ProviderContext) -> Deepgram {
    Deepgram {
        listen: endpoint(&base_url, "listen"),
        speak: endpoint(&base_url, "speak"),
        projects: endpoint(&base_url, "projects"),
        context,
    }
}

impl Deepgram {
    /// Checks the key with the list of the key's projects,
    /// `GET <base URL>/projects`, which costs nothing.
    ///
    /// # Errors
    ///
    /// The error of the call, as for a request of speech: of kind `Auth`
    /// when Deepgram rejected the key.
    pub async fn check_key(&self) -> Result<(), ProviderError> {
        let request = self.context.http.get(self.projects.clone());
        self.send(request).await.map(|_| ())
    }

    /// Sends `request` with the key and reads the whole answer.
    ///
    /// # Errors
    ///
    /// Returns an `Auth` error, before anything is sent, when the key is
    /// empty or cannot be a header value, a `Timeout` or `Transport` error
    /// when no answer arrives or it cannot be read, and the error for its
    /// status when the answer is not a success.
    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Answer, ProviderError> {
        let credential = self.context.credential.expose();
        let response = request
            .header(
                AUTHORIZATION,
                upstream::header_value(AUTH_SCHEME, credential)?,
            )
            .send()
            .await
            .map_err(|failure| upstream::from_send(&failure))?;
        let status = response.status().as_u16();
        let success = response.status().is_success();
        let headers = response.headers().clone();
        let body = response.bytes().await;
        if !success {
            let body = body.unwrap_or_default();
            return Err(error::from_status(status, &headers, &body, credential));
        }
        let content_type = headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        Ok(Answer {
            status,
            content_type,
            body: body.map_err(|failure| upstream::from_send(&failure))?,
        })
    }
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
    content_type: Option<String>,
    body: Bytes,
}

impl Answer {
    /// Whether the answer says its body is JSON.
    fn is_json(&self) -> bool {
        let Some(content_type) = &self.content_type else {
            return false;
        };
        let media_type = content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        media_type == "application/json" || media_type.ends_with("+json")
    }
}
