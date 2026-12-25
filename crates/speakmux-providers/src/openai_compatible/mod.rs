//! The adapter for servers that speak the OpenAI audio format: OpenAI itself,
//! the vendors that copied its API, and self-hosted servers.
//!
//! A vendor module builds [`OpenAiCompatible`] with its own base URL and
//! [`VendorOptions`]. The adapter sends `POST <base URL>/audio/transcriptions`
//! as a multipart form and `POST <base URL>/audio/speech` as JSON, both with
//! the credential as a bearer token. A key is checked with `GET <base
//! URL>/models`. Speech is transcribed while it is spoken over a WebSocket at
//! `<base URL>/realtime`, for a vendor that has it.

mod error;
mod items;
mod options;
mod session;
mod stt;
mod stt_stream;
#[cfg(test)]
mod tests;
mod tts;

use bytes::Bytes;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Response, StatusCode};
use speakmux_core::speech::{KeyCheck, OfferedModel, ProviderContext, ProviderError};
use url::Url;

use crate::pass_through::{Endpoint, KeyHeader, Native};
use crate::upstream;

pub use options::{Capability, VendorOptions};

/// What an app reaches of a server of this format at `/passthrough/`: the paths
/// below its `base_url`, so that nothing else on that server can be called.
pub(crate) const NATIVE: Native = Native {
    base_url: None,
    below: "",
    key: KeyHeader::Bearer,
    endpoints: &[
        Endpoint::get("/models"),
        Endpoint::get("/models/{id}"),
        Endpoint::post("/audio/transcriptions"),
        Endpoint::post("/audio/translations"),
        Endpoint::post("/audio/speech"),
    ],
};

/// A speech-to-text and text-to-speech provider that speaks the OpenAI audio
/// format.
pub struct OpenAiCompatible {
    models: Url,
    transcriptions: Url,
    speech: Url,
    realtime: Url,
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
            realtime: endpoint(&base_url, "realtime"),
            context,
            options,
        }
    }

    /// Checks the credential with `GET <base URL>/models`, the list of
    /// models, which costs nothing, and reads the list: the `id` of each
    /// entry of `data`, with no side, as OpenAI's list gives none. An answer
    /// that is not such a list still means the credential works; its check
    /// has no list.
    ///
    /// # Errors
    ///
    /// The error of the call, as for a request of speech: of kind
    /// `Auth` when the server rejected the credential.
    pub async fn check_key(&self) -> Result<KeyCheck, ProviderError> {
        let request = self.context.http.get(self.models.clone());
        let answer = self.send(request).await?;
        Ok(read_models(&answer.body))
    }

    /// Sends `request` with the credential and reads the whole answer.
    ///
    /// # Errors
    ///
    /// Those of [`open`](Self::open), and a `Timeout` or `Transport` error
    /// when the answer cannot be read.
    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Answer, ProviderError> {
        let response = self.open(request).await?;
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        Ok(Answer {
            status: response.status().as_u16(),
            content_type,
            body: response
                .bytes()
                .await
                .map_err(|failure| upstream::from_send(&failure))?,
        })
    }

    /// Sends `request` with the credential and gives the answer, its body
    /// not read, once it is a success or a WebSocket.
    ///
    /// # Errors
    ///
    /// Returns an `Auth` error, before anything is sent, when the credential
    /// is empty or cannot be a header value, a `Timeout` or `Transport` error
    /// when no answer arrives, and the error for its status for any other
    /// answer.
    async fn open(&self, request: reqwest::RequestBuilder) -> Result<Response, ProviderError> {
        let credential = self.context.credential.expose();
        let response = request
            .header(
                AUTHORIZATION,
                upstream::header_value("Bearer ", credential)?,
            )
            .send()
            .await
            .map_err(|failure| upstream::from_send(&failure))?;
        let status = response.status();
        if status.is_success() || status == StatusCode::SWITCHING_PROTOCOLS {
            return Ok(response);
        }
        let headers = response.headers().clone();
        let body = response.bytes().await.unwrap_or_default();
        Err(error::from_status(
            status.as_u16(),
            &headers,
            &body,
            credential,
        ))
    }
}

/// The models of an OpenAI-style list, `{"data": [{"id": ...}]}`; a check
/// without a list when the body is not one.
fn read_models(body: &[u8]) -> KeyCheck {
    #[derive(serde::Deserialize)]
    struct List {
        data: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        id: String,
    }
    match serde_json::from_slice::<List>(body) {
        Ok(list) => KeyCheck::with_list(
            list.data
                .into_iter()
                .filter(|entry| !entry.id.is_empty())
                .map(|entry| OfferedModel::named(entry.id))
                .collect(),
        ),
        Err(_) => KeyCheck::without_list(),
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
