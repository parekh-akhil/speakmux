use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use bytes::Bytes;
use url::Url;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::fields;
use super::harness::test_context;
use super::recording::Recording;
use crate::speech::ProviderContext;

/// The status a server with no recording answers with.
const NOT_FOUND: u16 = 404;

/// The tolerance when a request field is compared with a number.
const NUMBER_TOLERANCE: f64 = 1e-6;

type LastRequest = Arc<Mutex<Option<SeenRequest>>>;

/// A local HTTP server that gives every request the same answer and remembers
/// the last request it saw. It stops when it is dropped.
pub struct ReplayServer {
    server: MockServer,
    last: LastRequest,
}

impl ReplayServer {
    async fn start(template: ResponseTemplate) -> Self {
        let server = MockServer::start().await;
        let last = LastRequest::default();
        let responder = Responder {
            template,
            last: Arc::clone(&last),
        };
        Mock::given(any())
            .respond_with(responder)
            .mount(&server)
            .await;
        Self { server, last }
    }

    /// The server's base URL, `http://127.0.0.1:<port>/`.
    pub fn url(&self) -> Url {
        Url::parse(&self.server.uri()).expect("the replay server's address is a URL")
    }

    /// The most recent request the server received, or `None` when it has
    /// received none.
    pub fn last_request(&self) -> Option<SeenRequest> {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Builds a provider that talks to this server: `build` is given the
    /// server's base URL and the [`test_context`].
    pub fn provider<P>(&self, build: impl FnOnce(Url, ProviderContext) -> P) -> P {
        build(self.url(), test_context())
    }
}

impl fmt::Debug for ReplayServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReplayServer")
            .field("url", &self.server.uri())
            .finish_non_exhaustive()
    }
}

struct Responder {
    template: ResponseTemplate,
    last: LastRequest,
}

impl Respond for Responder {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let seen = SeenRequest::of(request);
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(seen);
        self.template.clone()
    }
}

/// Starts a server that answers any request with `recording`: its status, its
/// headers and its body.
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
/// and still remembers it, which shows whether a provider sent anything.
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
    /// The path of the URL, for example `/audio/transcriptions`.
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
        self.fields().iter().any(|(_, found)| found == value)
    }

    /// Whether some field of the request is this number.
    pub fn has_number(&self, number: f64) -> bool {
        self.fields()
            .iter()
            .filter_map(|(_, found)| found.parse::<f64>().ok())
            .any(|found| (found - number).abs() < NUMBER_TOLERANCE)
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
