//! The adapter for servers that speak the OpenAI audio format: OpenAI itself,
//! the vendors that copied its API, and self-hosted servers.
//!
//! A vendor module builds [`OpenAiCompatible`] with its own base URL and
//! [`VendorOptions`]. The adapter sends `POST <base URL>/audio/transcriptions`
//! as a multipart form and `POST <base URL>/audio/speech` as JSON, both with
//! the credential as a bearer token. A key is checked with `GET <base
//! URL>/models`.

mod error;
mod options;
mod stt;
#[cfg(test)]
mod tests;
mod tts;

use bytes::Bytes;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use speakmux_core::speech::{ErrorKind, ProviderContext, ProviderError, Refusal};
use url::Url;

pub use options::{Capability, VendorOptions};

/// A speech-to-text and text-to-speech provider that speaks the OpenAI audio
/// format.
pub struct OpenAiCompatible {
    models: Url,
    transcriptions: Url,
    speech: Url,
    context: ProviderContext,
    options: VendorOptions,
}

impl OpenAiCompatible {
    /// Builds the adapter for the server at `base_url`.
    ///
    /// `base_url` is the part of the address before `/audio`, for example
    /// `https://api.example.com/openai/v1`. It may end with a `/` or not, and
    /// a query on it is kept on every request. `context` holds the HTTP
    /// client and the credential, which is sent as a bearer token. The
    /// credential must not be empty and may hold visible ASCII characters,
    /// with spaces and tabs between them; a request with any other credential
    /// fails with an `Auth` error and is not sent. `options` says what the vendor
    /// lacks, which voices each of its models has and at which rate it
    /// returns PCM; [`VendorOptions::default`] supports everything and lists
    /// no voices.
    pub fn new(base_url: Url, context: ProviderContext, options: VendorOptions) -> Self {
        Self {
            models: endpoint(&base_url, "models"),
            transcriptions: endpoint(&base_url, "audio/transcriptions"),
            speech: endpoint(&base_url, "audio/speech"),
            context,
            options,
        }
    }

    /// Checks the credential with `GET <base URL>/models`, the list of
    /// models, which costs nothing.
    ///
    /// # Errors
    ///
    /// The error of the call, as [`send`](Self::send) gives it: of kind
    /// `Auth` when the server rejected the credential.
    pub async fn check_key(&self) -> Result<(), ProviderError> {
        let request = self.context.http.get(self.models.clone());
        self.send(request).await.map(|_| ())
    }

    /// Sends `request` with the credential and reads the whole answer.
    ///
    /// # Errors
    ///
    /// Returns an `Auth` error, before anything is sent, when the credential
    /// is empty or cannot be a header value, a `Timeout` or `Transport` error when no
    /// answer arrives or it cannot be read, and the error for its status when
    /// the answer is not a success.
    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Answer, ProviderError> {
        let credential = self.context.credential.expose();
        let response = request
            .header(AUTHORIZATION, bearer(credential)?)
            .send()
            .await
            .map_err(|failure| error::from_send(&failure))?;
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
            body: body.map_err(|failure| error::from_send(&failure))?,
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

/// The `Authorization` header value for `credential`, marked as sensitive so
/// that it is left out of debug output.
///
/// # Errors
///
/// Returns an [`ErrorKind::Auth`] error when the credential is empty, which
/// it also is when it was made of whitespace only, and when it holds anything
/// but visible ASCII characters, spaces and tabs, for example a line end in
/// its middle. Such a value cannot be sent, and no server would accept it as
/// a key, so the failure is reported as a rejected credential and not as a
/// transport failure that a retry might cure. Both messages are fixed text.
fn bearer(credential: &str) -> Result<HeaderValue, ProviderError> {
    if credential.is_empty() {
        return Err(ProviderError::refused(
            ErrorKind::Auth,
            Refusal::Other("no credential is set for this provider, so nothing was sent"),
        ));
    }
    let mut value = HeaderValue::from_str(&format!("Bearer {credential}")).map_err(|_| {
        ProviderError::refused(
            ErrorKind::Auth,
            Refusal::Other(
                "the credential cannot be sent: it holds a character that is not allowed in a \
                 header",
            ),
        )
    })?;
    value.set_sensitive(true);
    Ok(value)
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
