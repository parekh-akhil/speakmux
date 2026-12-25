//! Deepgram: Nova-3 speech to text, also live, and Aura-2 speech, over
//! Deepgram's own API.
//!
//! Deepgram does not speak the OpenAI audio format, so this adapter has code
//! of its own. A transcription is `POST <base URL>/listen`, with the clip as
//! the raw request body, its media type as `Content-Type`, and every option
//! in the query. Speech is `POST <base URL>/speak`, with `{"text": ...}` as a
//! JSON body and every option in the query. The key goes as
//! `Authorization: Token <key>`. A live transcription is a WebSocket at
//! `<base URL>/listen` (`session.rs`). Callbacks are not used.
//!
//! Deepgram's query holds the terms of a prompt, so no error of this module
//! repeats a URL: a failed send is reported in fixed words, as for every
//! HTTP adapter of this crate.
//!
//! Deepgram gives every request an id: `metadata.request_id` of a
//! transcription and the `dg-request-id` header of an answer. The adapter
//! keeps it on the transcript or the speech, and reads what Deepgram billed
//! for it with `GET <base URL>/projects/{project}/requests/{id}`, for the
//! projects the key may read, with the same key
//! ([`Deepgram::billed_cost`]).

mod error;
#[cfg(test)]
mod live;
mod phrases;
#[cfg(test)]
mod scrub;
mod session;
mod stt;
#[cfg(test)]
mod tests;
mod transcript;
mod tts;
mod voices;

use bytes::Bytes;
use reqwest::StatusCode;
use reqwest::header::AUTHORIZATION;
use speakmux_core::config::ChainKind;
use speakmux_core::speech::{
    BilledCost, ErrorKind, KeyCheck, OfferedModel, ProviderContext, ProviderError,
};
use url::Url;

use crate::pass_through::{Endpoint, KeyHeader, Native};
use crate::upstream;

/// The base URL of Deepgram's API.
pub const BASE_URL: &str = "https://api.deepgram.com/v1";

/// What an app reaches of it at `/passthrough/`.
pub(crate) const NATIVE: Native = Native {
    base_url: Some(BASE_URL),
    below: "/v1",
    key: KeyHeader::Token,
    endpoints: &[
        Endpoint::get("/v1/models"),
        Endpoint::get("/v1/models/{id}"),
        Endpoint::post("/v1/listen"),
        Endpoint::post("/v1/speak"),
    ],
};

/// What goes before the key in the `Authorization` header.
const AUTH_SCHEME: &str = "Token ";

/// The header of an answer that holds the id Deepgram gave the request.
pub const REQUEST_ID_HEADER: &str = "dg-request-id";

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
    /// `GET <base URL>/projects`, which costs nothing, then reads the models
    /// each project may use, `GET <base URL>/projects/{id}/models`, for at
    /// most [`MOST_PROJECTS`] projects.
    ///
    /// Speech-to-text models are listed by their `canonical_name` and by their
    /// `architecture` (`nova-3`), which is what a request names. Deepgram
    /// lists text to speech one voice at a time (`aura-2-thalia-en`): each
    /// comes under its `architecture` (`aura-2`), with the voice kept in the
    /// model's voices. When the projects cannot be read from the answer, or a
    /// list of models cannot be read, the key still works and the check has
    /// no list.
    ///
    /// # Errors
    ///
    /// The error of the list of projects, as for a request of speech: of kind
    /// `Auth` when Deepgram rejected the key.
    pub async fn check_key(&self) -> Result<KeyCheck, ProviderError> {
        let request = self.context.http.get(self.projects.clone());
        let answer = self.send(request).await?;
        let Some(projects) = read_projects(&answer.body) else {
            return Ok(KeyCheck::without_list());
        };
        let mut models = Vec::new();
        for project in projects.iter().take(MOST_PROJECTS) {
            let Some(url) = self.project_models(project) else {
                return Ok(KeyCheck::without_list());
            };
            let Ok(answer) = self.send(self.context.http.get(url)).await else {
                return Ok(KeyCheck::without_list());
            };
            let Some(found) = read_models(&answer.body) else {
                return Ok(KeyCheck::without_list());
            };
            models.extend(found);
        }
        Ok(KeyCheck::with_list(models))
    }

    /// `<base URL>/projects/{project}/models`, with the project as one
    /// segment of the path; `None` when the base URL cannot take segments.
    fn project_models(&self, project: &str) -> Option<Url> {
        let mut url = self.projects.clone();
        url.path_segments_mut().ok()?.push(project).push("models");
        Some(url)
    }

    /// What Deepgram billed for the request it numbered `request`: read with
    /// `GET <base URL>/projects/{project}/requests/{request}` for each of
    /// the key's projects (at most [`MOST_PROJECTS`]) until one knows it.
    /// The cost is `response.details.usd` of the request, which Deepgram
    /// fills in once it has recorded the request; before that the request
    /// is pending. A key whose projects all answer 404 does not know the
    /// request, yet or at all.
    ///
    /// # Errors
    ///
    /// The error of the list of projects, or of a project's answer that is
    /// neither a success nor 404: of kind `Auth` for 401 or 403, when the key
    /// may not read the requests, which takes the `usage:read` scope of
    /// Deepgram's Member role and above.
    pub async fn billed_cost(&self, request: &str) -> Result<BilledCost, ProviderError> {
        self.read_billed_cost(request)
            .await
            .map_err(|error| match error.status() {
                Some(status @ (401 | 403)) => ProviderError::new(
                    ErrorKind::Auth,
                    "the key may not read what Deepgram billed: it needs the usage:read scope, \
                     which the Member role and above have",
                )
                .with_status(status),
                _ => error,
            })
    }

    /// [`Self::billed_cost`], with Deepgram's own error for a refusal.
    async fn read_billed_cost(&self, request: &str) -> Result<BilledCost, ProviderError> {
        let answer = self
            .send(self.context.http.get(self.projects.clone()))
            .await?;
        let projects = read_projects(&answer.body).ok_or_else(|| {
            error::invalid_response(
                answer.status,
                "the provider's list of projects cannot be read",
            )
        })?;
        for project in projects.iter().take(MOST_PROJECTS) {
            let Some(url) = self.project_request(project, request) else {
                continue;
            };
            match self.send(self.context.http.get(url)).await {
                Ok(answer) => return Ok(read_billed(&answer.body)),
                Err(error) if error.status() == Some(404) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(BilledCost::NotFound)
    }

    /// `<base URL>/projects/{project}/requests/{request}`; `None` when the
    /// base URL cannot take segments.
    fn project_request(&self, project: &str, request: &str) -> Option<Url> {
        let mut url = self.projects.clone();
        url.path_segments_mut()
            .ok()?
            .push(project)
            .push("requests")
            .push(request);
        Some(url)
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
        let response = self.open(request).await?;
        let json = upstream::says_json(response.headers());
        let request_id = request_id(&response);
        Ok(Answer {
            status: response.status().as_u16(),
            json,
            request_id,
            body: response
                .bytes()
                .await
                .map_err(|failure| upstream::from_send(&failure))?,
        })
    }

    /// Sends `request` with the key and gives the answer once its headers
    /// have arrived, with the body or the WebSocket still to read.
    ///
    /// # Errors
    ///
    /// Those of [`send`](Self::send), but for a body that cannot be read.
    async fn open(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, ProviderError> {
        let credential = self.context.credential.expose();
        let response = request
            .header(
                AUTHORIZATION,
                upstream::header_value(AUTH_SCHEME, credential)?,
            )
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

/// The most projects of one key whose models a check reads.
pub const MOST_PROJECTS: usize = 10;

/// The ids of the projects of `{"projects": [{"project_id": ...}]}`; `None`
/// when the body is not such a list.
fn read_projects(body: &[u8]) -> Option<Vec<String>> {
    #[derive(serde::Deserialize)]
    struct List {
        projects: Vec<Project>,
    }
    #[derive(serde::Deserialize)]
    struct Project {
        project_id: String,
    }
    let list: List = serde_json::from_slice(body).ok()?;
    Some(
        list.projects
            .into_iter()
            .map(|project| project.project_id)
            .filter(|id| !id.is_empty())
            .collect(),
    )
}

/// The models of `{"stt": [...], "tts": [...]}`, as
/// [`Deepgram::check_key`] says; `None` when the body is not such a list.
fn read_models(body: &[u8]) -> Option<Vec<OfferedModel>> {
    #[derive(serde::Deserialize)]
    struct List {
        #[serde(default)]
        stt: Vec<Entry>,
        #[serde(default)]
        tts: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        #[serde(default)]
        canonical_name: String,
        #[serde(default)]
        architecture: String,
    }
    let list: List = serde_json::from_slice(body).ok()?;
    let mut models = Vec::new();
    for entry in list.stt {
        for id in [entry.canonical_name, entry.architecture] {
            if !id.is_empty() {
                models.push(OfferedModel::on(id, ChainKind::Stt));
            }
        }
    }
    for entry in list.tts {
        let (id, voice) = match (
            entry.architecture.is_empty(),
            entry.canonical_name.is_empty(),
        ) {
            (false, false) => (entry.architecture, Some(entry.canonical_name)),
            (false, true) => (entry.architecture, None),
            (true, false) => (entry.canonical_name, None),
            (true, true) => continue,
        };
        let mut model = OfferedModel::on(id, ChainKind::Tts);
        model.voices.extend(voice);
        models.push(model);
    }
    Some(models)
}

/// `base_url` with `rest` added to its path, whether or not that path ends
/// with a `/`.
fn endpoint(base_url: &Url, rest: &str) -> Url {
    let mut url = base_url.clone();
    let base = base_url.path().trim_end_matches('/');
    url.set_path(&format!("{base}/{rest}"));
    url
}

/// The `dg-request-id` header of `answer`.
fn request_id(answer: &reqwest::Response) -> Option<String> {
    answer
        .headers()
        .get(REQUEST_ID_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

/// A successful answer, read to its end.
struct Answer {
    status: u16,
    /// Whether the answer says its body is JSON.
    json: bool,
    /// The `dg-request-id` header.
    request_id: Option<String>,
    body: Bytes,
}

/// What one request of `GET /projects/{project}/requests/{id}` says was
/// billed: `request.response.details.usd`, or `response.details.usd` at
/// the top of an older answer. A request without it is pending.
fn read_billed(body: &[u8]) -> BilledCost {
    let Ok(answer) = serde_json::from_slice::<serde_json::Value>(body) else {
        return BilledCost::Pending;
    };
    let usd = answer
        .pointer("/request/response/details/usd")
        .or_else(|| answer.pointer("/response/details/usd"))
        .and_then(serde_json::Value::as_f64)
        .filter(|usd| usd.is_finite() && *usd >= 0.0);
    usd.map_or(BilledCost::Pending, BilledCost::Usd)
}
