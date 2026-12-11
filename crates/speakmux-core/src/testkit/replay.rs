use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use url::Url;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::fields;
use super::harness::test_context;
use super::recording::Recording;
use crate::speech::ProviderContext;

/// The path every kit server puts its base URL under. A real provider's base
/// URL has a path too (`/v1`, `/openai/v1`), so a provider that joins its
/// paths onto the base wrongly sends its request somewhere else and fails.
pub(super) const ROOT: &str = "/v1/";

/// The status a server with no recording answers with, and any server
/// answers with outside [`ROOT`].
pub(super) const NOT_FOUND: u16 = 404;

/// The tolerance when a request field is compared with a number.
const NUMBER_TOLERANCE: f64 = 1e-6;

/// What a server and its responder share.
#[derive(Default)]
struct Shared {
    last: Mutex<Option<SeenRequest>>,
    delay: Mutex<Duration>,
}

/// A local HTTP server that gives every request under its base URL the same
/// answer and remembers the last request it saw. It stops when it is dropped.
pub struct ReplayServer {
    server: MockServer,
    shared: Arc<Shared>,
}

impl ReplayServer {
    async fn start(template: ResponseTemplate) -> Self {
        let shared = Arc::new(Shared::default());
        let responder = Responder {
            template,
            shared: Arc::clone(&shared),
        };
        let server = started(responder).await;
        Self { server, shared }
    }

    /// The server's base URL, `http://127.0.0.1:<port>/v1/`.
    ///
    /// The path is there on purpose. The server gives its answer only to
    /// requests under `/v1/` and answers everything else with status 404, so
    /// a provider must send its requests under the base URL it was given, as
    /// it must with a real provider whose base URL has a path.
    pub fn url(&self) -> Url {
        base_url(&self.server)
    }

    /// Makes the server wait for `delay` before each answer under its base
    /// URL, so a test can make a client's timeout fire.
    #[must_use]
    pub fn delayed(self, delay: Duration) -> Self {
        *lock(&self.shared.delay) = delay;
        self
    }

    /// The most recent request the server received, under its base URL or
    /// not, or `None` when it has received none.
    pub fn last_request(&self) -> Option<SeenRequest> {
        lock(&self.shared.last).clone()
    }

    /// Builds a provider that talks to this server: `build` is given the
    /// server's base URL and the [`test_context`].
    pub fn provider<P>(&self, build: impl FnOnce(Url, ProviderContext) -> P) -> P {
        build(self.url(), test_context())
    }
}

/// Starts a local server that answers every request with `responder`.
pub(super) async fn started(responder: impl Respond + 'static) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(responder)
        .mount(&server)
        .await;
    server
}

/// The base URL of a kit server: its address followed by [`ROOT`].
pub(super) fn base_url(server: &MockServer) -> Url {
    Url::parse(&format!("{}{ROOT}", server.uri())).expect("a kit server's address is a URL")
}

/// Locks `mutex`; a panic in another holder does not make the value unusable.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Responder {
    template: ResponseTemplate,
    shared: Arc<Shared>,
}

impl Respond for Responder {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let seen = SeenRequest::of(request);
        let under_root = seen.path.starts_with(ROOT);
        *lock(&self.shared.last) = Some(seen);
        if !under_root {
            return ResponseTemplate::new(NOT_FOUND);
        }
        let delay = *lock(&self.shared.delay);
        self.template.clone().set_delay(delay)
    }
}

/// Starts a server that answers any request under its base URL with
/// `recording`: its status, its headers and its body.
///
/// # Panics
///
/// Panics when the recording's status is not an HTTP status or one of its
/// headers is not a valid header. A recording read with
/// [`load`](super::load) always has a valid status.
pub async fn replay(recording: &Recording) -> ReplayServer {
    let mut template = ResponseTemplate::new(recording.status);
    for (name, value) in &recording.headers {
        template = template.insert_header(name.as_str(), value.as_str());
    }
    ReplayServer::start(template.set_body_bytes(recording.body.to_vec())).await
}

/// Starts a server with no recording. It answers any request with status 404
/// and still remembers it, which shows whether a provider sent anything. Its
/// base URL has the same shape as that of a server started by [`replay`].
pub async fn silent() -> ReplayServer {
    ReplayServer::start(ResponseTemplate::new(NOT_FOUND)).await
}

/// A request a [`ReplayServer`] received.
///
/// Header values are not kept, so a credential sent in a header cannot end up
/// in a failure message. The `Debug` output gives the length of the body, not
/// the body.
#[derive(Clone, PartialEq, Eq)]
pub struct SeenRequest {
    /// The HTTP method in upper case, for example `POST`.
    pub method: String,
    /// The path of the URL, for example `/v1/audio/transcriptions`.
    pub path: String,
    /// The query string of the URL as it was sent, without the `?`.
    pub query: Option<String>,
    /// The names of the request headers, in lower case.
    pub header_names: Vec<String>,
    /// The request body.
    pub body: Bytes,
}

impl SeenRequest {
    fn of(request: &Request) -> Self {
        Self {
            method: request.method.as_str().to_owned(),
            path: request.url.path().to_owned(),
            query: request.url.query().map(str::to_owned),
            header_names: request
                .headers
                .keys()
                .map(|name| name.as_str().to_owned())
                .collect(),
            body: Bytes::copy_from_slice(&request.body),
        }
    }

    /// The fields the request carried, as `(name, value)` pairs: the query
    /// pairs first, then the fields of the body.
    ///
    /// The body is read as JSON, as a multipart form or as a URL-encoded form,
    /// whichever it is. In JSON a nested field is named with dots (`voice.id`)
    /// and an array item with `[]` (`tags[]`); numbers and booleans are given
    /// as text and nulls are left out. In a multipart form only the text parts
    /// are fields; an uploaded file is not. A body in no known shape has no
    /// fields.
    pub fn fields(&self) -> Vec<(String, String)> {
        fields::of(self.query.as_deref(), &self.body)
    }

    /// Whether some field of the request has exactly this value.
    pub fn has_value(&self, value: &str) -> bool {
        self.carries(None, &Sent::Text(value))
    }

    /// Whether some field of the request is this number.
    pub fn has_number(&self, number: f64) -> bool {
        self.carries(None, &Sent::Number(number))
    }

    /// Whether the field `field` holds `sent`, or, when no field is named,
    /// whether any field does.
    pub(super) fn carries(&self, field: Option<&str>, sent: &Sent<'_>) -> bool {
        self.fields()
            .iter()
            .filter(|(name, _)| field.is_none_or(|expected| name == expected))
            .any(|(_, found)| sent.is(found))
    }
}

impl fmt::Debug for SeenRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SeenRequest")
            .field("method", &self.method)
            .field("path", &self.path)
            .field("query", &self.query)
            .field("header_names", &self.header_names)
            .field("body", &format_args!("{} bytes", self.body.len()))
            .finish()
    }
}

/// A value a check expects a request to carry.
pub(super) enum Sent<'a> {
    /// A field with exactly this text.
    Text(&'a str),
    /// A field that reads as this number.
    Number(f64),
}

impl Sent<'_> {
    fn is(&self, found: &str) -> bool {
        match self {
            Self::Text(text) => found == *text,
            Self::Number(number) => found
                .parse::<f64>()
                .is_ok_and(|found| (found - number).abs() < NUMBER_TOLERANCE),
        }
    }
}
