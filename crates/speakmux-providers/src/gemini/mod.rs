//! Gemini: speech to text and speech over the Gemini API's Interactions
//! endpoint.
//!
//! The Gemini API does not speak the OpenAI audio format, so this adapter has
//! code of its own. Both sides are `POST <base URL>/interactions` with a JSON
//! body. A clip goes inline in that body, in base64; speech comes back in
//! base64 inside the JSON answer. The key goes in the `x-goog-api-key`
//! header and never in the URL. Every request sets `"store": false`, so
//! Google is not asked to keep the request and its answer. A live
//! transcription is a WebSocket of the Live API (`session.rs`). The Files
//! API, Vertex AI and the older `generateContent` endpoint are not used.
//!
//! Where Google's guide pages and its API reference name a field
//! differently, the adapter follows the guide pages, read on 2026-12-18; the
//! module of each side says which fields those are.

mod error;
mod interaction;
#[cfg(test)]
mod live;
#[cfg(test)]
mod scrub;
mod session;
mod spoken;
mod stt;
#[cfg(test)]
mod tests;
mod transcript;
mod tts;
mod voices;

use bytes::Bytes;
use reqwest::StatusCode;
use reqwest::header::{CONTENT_TYPE, HeaderName};
use speakmux_core::speech::{ErrorKind, KeyCheck, OfferedModel, ProviderContext, ProviderError};
use url::Url;

use crate::pass_through::{Endpoint, KeyHeader, Native};
use crate::upstream;

/// The base URL of the Gemini API.
pub const BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

/// What an app reaches of it at `/passthrough/`. Gemini's speech and chat
/// models share these endpoints, so an app that reaches them reaches both.
pub(crate) const NATIVE: Native = Native {
    base_url: Some(BASE_URL),
    below: "/v1beta",
    key: KeyHeader::Google,
    endpoints: &[
        Endpoint::get("/v1beta/models"),
        Endpoint::get("/v1beta/models/{id}"),
        Endpoint::post("/v1beta/interactions"),
        Endpoint::post("/v1beta/models/{id}:generateContent"),
        Endpoint::post("/v1beta/models/{id}:streamGenerateContent"),
    ],
};

/// The path of the Live API's WebSocket, which is not below the base URL's.
const LIVE: &str = "/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";

/// The header that carries the key.
const KEY_HEADER: HeaderName = HeaderName::from_static("x-goog-api-key");

/// The media type of every request body.
const JSON: &str = "application/json";

/// A provider that talks to the Gemini API.
pub struct Gemini {
    interactions: Url,
    models: Url,
    live: Url,
    context: ProviderContext,
}

/// Builds the provider that talks to the Gemini API at [`BASE_URL`].
///
/// `context` holds the HTTP client and the Gemini API key.
///
/// # Errors
///
/// Returns an [`ErrorKind::InvalidRequest`] error when [`BASE_URL`] cannot be
/// read as a URL. The constant is a valid URL, and a test holds it to that,
/// so the error does not arise; it is returned because nothing in this crate
/// may panic.
pub fn provider(context: ProviderContext) -> Result<Gemini, ProviderError> {
    let base_url = Url::parse(BASE_URL).map_err(|_| {
        ProviderError::new(
            ErrorKind::InvalidRequest,
            "the Gemini API's base URL is not a URL",
        )
    })?;
    Ok(provider_at(base_url, context))
}

/// Builds the Gemini provider for another base URL than [`BASE_URL`]: a
/// local server that replays answers, or one that passes requests on to
/// Google and keeps the answers.
///
/// `base_url` is the part of the address before `/interactions`. It may end
/// with a `/` or not, and a query on it is kept. The key in `context` must
/// not be empty and may hold visible ASCII characters, with spaces and tabs
/// between them; a request with any other key fails with an `Auth` error and
/// is not sent.
pub fn provider_at(base_url: Url, context: ProviderContext) -> Gemini {
    let mut interactions = base_url.clone();
    let base = base_url.path().trim_end_matches('/');
    interactions.set_path(&format!("{base}/interactions"));
    let mut models = base_url.clone();
    models.set_path(&format!("{base}/models"));
    let mut live = base_url.clone();
    live.set_path(LIVE);
    Gemini {
        interactions,
        models,
        live,
        context,
    }
}

impl Gemini {
    /// Checks the key with the list of models, `GET <base URL>/models`,
    /// which costs nothing, and reads the list: each model's `name` without
    /// its `models/` prefix, with no side. The list comes in pages of up to
    /// 1000 (`pageSize`); the pages after the first are asked for with the
    /// answer's `nextPageToken`, at most [`MOST_PAGES`] pages in all. Google
    /// gives every key the same list, so it shows that a model exists, not
    /// that the key still has quota for it.
    ///
    /// When a page cannot be read, or a later page fails, the key still works
    /// and the check has no list.
    ///
    /// # Errors
    ///
    /// The error of the first page, as for a request of speech: of kind
    /// `Auth` when Google rejected the key.
    pub async fn check_key(&self) -> Result<KeyCheck, ProviderError> {
        let mut models = Vec::new();
        let mut token: Option<String> = None;
        for page in 0..MOST_PAGES {
            let mut url = self.models.clone();
            url.query_pairs_mut().append_pair("pageSize", "1000");
            if let Some(token) = &token {
                url.query_pairs_mut().append_pair("pageToken", token);
            }
            let answer = match self.answer(self.context.http.get(url)).await {
                Ok(answer) => answer,
                Err(error) if page == 0 => return Err(error),
                Err(_) => return Ok(KeyCheck::without_list()),
            };
            let Some((found, next)) = read_models(&answer.body) else {
                return Ok(KeyCheck::without_list());
            };
            models.extend(found);
            match next {
                Some(next) => token = Some(next),
                None => return Ok(KeyCheck::with_list(models)),
            }
        }
        Ok(KeyCheck::without_list())
    }

    /// Sends `body`, a JSON document, to the Interactions endpoint with the
    /// key, and reads the whole answer.
    ///
    /// # Errors
    ///
    /// Returns an `Auth` error, before anything is sent, when the key is
    /// empty or cannot be a header value, a `Timeout` or `Transport` error
    /// when no answer arrives or it cannot be read, and the error for its
    /// status when the answer is not a success.
    async fn send(&self, body: Vec<u8>) -> Result<Answer, ProviderError> {
        self.answer(self.interact(body)).await
    }

    /// The call that sends `body` to the Interactions endpoint, without the
    /// key.
    fn interact(&self, body: Vec<u8>) -> reqwest::RequestBuilder {
        self.context
            .http
            .post(self.interactions.clone())
            .header(CONTENT_TYPE, JSON)
            .body(body)
    }

    /// Sends `request` with the key and reads the whole answer; the errors
    /// are those of [`send`](Self::send).
    async fn answer(&self, request: reqwest::RequestBuilder) -> Result<Answer, ProviderError> {
        let response = self.open(request).await?;
        Ok(Answer {
            status: response.status().as_u16(),
            body: response
                .bytes()
                .await
                .map_err(|failure| upstream::from_send(&failure))?,
        })
    }

    /// Sends `request` with the key in its header, never in the address, and
    /// gives the answer once its headers have arrived, with the body still to
    /// read; the errors are those of [`send`](Self::send), but for a body
    /// that cannot be read.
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

/// The most pages of the list of models one check reads; a longer list
/// leaves the check without a list.
pub const MOST_PAGES: usize = 10;

/// The models of one page of `{"models": [{"name": "models/..."}],
/// "nextPageToken": ...}`, and the token of the next page when there is one;
/// `None` when the body is not such a page.
fn read_models(body: &[u8]) -> Option<(Vec<OfferedModel>, Option<String>)> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Page {
        #[serde(default)]
        models: Vec<Entry>,
        #[serde(default)]
        next_page_token: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        name: String,
    }
    let page: Page = serde_json::from_slice(body).ok()?;
    let models = page
        .models
        .into_iter()
        .map(|entry| {
            entry
                .name
                .strip_prefix("models/")
                .map_or_else(|| entry.name.clone(), str::to_owned)
        })
        .filter(|id| !id.is_empty())
        .map(OfferedModel::named)
        .collect();
    let next = page.next_page_token.filter(|token| !token.is_empty());
    Some((models, next))
}

/// A successful answer, read to its end.
struct Answer {
    status: u16,
    body: Bytes,
}
