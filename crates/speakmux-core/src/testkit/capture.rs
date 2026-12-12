//! The capture server: a local server a live test puts between a provider and
//! the real vendor, so the vendor's answer can be kept as a recording.

#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderName};
use reqwest::redirect::Policy;
use url::Url;
use wiremock::{MockServer, Request, Respond, ResponseTemplate};

use super::recording::{Recording, allowed_headers};
use super::replay::{NOT_FOUND, ROOT, base_url, lock, started};
use crate::speech::http_client_from;

/// The status the caller gets when the upstream could not be asked.
const BAD_GATEWAY: u16 = 502;

/// The status the caller gets when the upstream did not answer in time.
const GATEWAY_TIMEOUT: u16 = 504;

/// How long the capture server waits for the whole answer of an upstream.
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(60);

/// Request headers that describe the connection to the capture server or the
/// encoding the caller accepts. They are not passed on: the HTTP client sets
/// its own for the connection to the upstream, and without `accept-encoding`
/// the upstream answers with the plain body.
const NOT_FORWARDED: [&str; 5] = [
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "accept-encoding",
];

/// Response headers that describe the connection to the upstream. The
/// capture server sets its own for the connection to the caller.
const NOT_RETURNED: [&str; 3] = ["content-length", "transfer-encoding", "connection"];

type LastAnswer = Arc<Mutex<Option<Answer>>>;

/// A local HTTP server that passes each request on to a real provider, hands
/// the provider's answer back unchanged and keeps the last answer so it can
/// be saved as a [`Recording`]. It stops when it is dropped.
///
/// A provider's live test builds the provider with [`CaptureServer::url`] in
/// place of the vendor's base URL, makes its call, and then saves
/// [`CaptureServer::last_recording`] with [`save`](super::save). The recording
/// is then the bytes the adapter itself parsed.
///
/// Nothing of a request is kept: not its headers, so not the credential, and
/// not its body.
pub struct CaptureServer {
    server: MockServer,
    last: LastAnswer,
}

impl CaptureServer {
    /// The server's base URL, `http://127.0.0.1:<port>/v1/`, to build the
    /// provider with.
    ///
    /// A request to `<base URL><rest>` is passed on to `<upstream><rest>`
    /// with the same method, headers and body. Its query comes after the
    /// query of the upstream's base URL, when that has one. A request outside
    /// the base URL is answered with status 404 and is not passed on.
    pub fn url(&self) -> Url {
        base_url(&self.server)
    }

    /// The upstream's most recent answer as a recording named `name`: its
    /// status, its body, and those of its headers that a recording may hold.
    ///
    /// It is `None` before the first request, and again after a request that
    /// was not passed on or whose upstream could not be reached or did not
    /// answer in time, so an older answer is never saved under the name of a
    /// call that failed.
    pub fn last_recording(&self, name: &str) -> Option<Recording> {
        let answer = lock(&self.last).clone()?;
        Some(Recording {
            name: name.to_owned(),
            status: answer.status,
            headers: allowed_headers(&text_headers(&answer.headers)),
            body: answer.body,
            note: None,
        })
    }
}

/// Starts a server that passes requests on to `upstream`, a provider's base
/// URL such as `https://api.example.com/openai/v1`.
///
/// The path of `upstream` is kept, with or without a `/` at its end:
/// `<base URL>audio/speech` goes to `https://api.example.com/openai/v1/audio/speech`.
/// A query on `upstream` is kept too, and the query of a request is added
/// after it.
///
/// The body is kept as the upstream sent it. The request is passed on without
/// its `accept-encoding` header, so a provider answers with a plain body; if
/// one compresses it all the same, the caller and the recording still get the
/// same bytes.
///
/// A redirect is not followed: the caller gets the upstream's 3xx answer as
/// it is, and that answer is what is kept.
///
/// When the upstream cannot be reached the caller gets status 502 with a
/// short text body, and when its whole answer has not arrived after 60
/// seconds the caller gets status 504. In both cases nothing is kept.
///
/// # Panics
///
/// Panics when the HTTP client that reaches the upstream cannot be built.
pub async fn capture(upstream: Url) -> CaptureServer {
    capture_with_timeout(upstream, UPSTREAM_TIMEOUT).await
}

/// [`capture`] with another wait for the upstream than [`UPSTREAM_TIMEOUT`].
async fn capture_with_timeout(upstream: Url, timeout: Duration) -> CaptureServer {
    // A call is made on a runtime that lives only as long as the call, so a
    // connection must not be kept for a later one.
    let builder = reqwest::Client::builder()
        .pool_max_idle_per_host(0)
        .redirect(Policy::none())
        .timeout(timeout);
    let last = LastAnswer::default();
    let forwarder = Forwarder {
        upstream,
        client: http_client_from(builder).expect("the capture server's HTTP client builds"),
        last: Arc::clone(&last),
    };
    CaptureServer {
        server: started(forwarder).await,
        last,
    }
}

/// What an upstream answered.
#[derive(Clone)]
struct Answer {
    status: u16,
    headers: HeaderMap,
    body: Bytes,
}

impl Answer {
    fn template(&self) -> ResponseTemplate {
        let mut template = ResponseTemplate::new(self.status);
        for (name, value) in &self.headers {
            if !is_listed(&NOT_RETURNED, name) {
                template = template.append_header(name.clone(), value.clone());
            }
        }
        template.set_body_bytes(self.body.to_vec())
    }
}

struct Forwarder {
    upstream: Url,
    client: reqwest::Client,
    last: LastAnswer,
}

impl Respond for Forwarder {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let outcome = match request.url.path().strip_prefix(ROOT) {
            Some(rest) => self.ask(self.target(rest, request.url.query()), request),
            None => Err(ResponseTemplate::new(NOT_FOUND)),
        };
        let (kept, template) = match outcome {
            Ok(answer) => {
                let template = answer.template();
                (Some(answer), template)
            }
            Err(template) => (None, template),
        };
        *lock(&self.last) = kept;
        template
    }
}

impl Forwarder {
    /// The upstream URL for the part of a request's path below [`ROOT`]. The
    /// request's query comes after the upstream's own. An empty query adds
    /// nothing, and the target has no query when both are empty or absent.
    fn target(&self, rest: &str, query: Option<&str>) -> Url {
        let mut target = self.upstream.clone();
        let base = self.upstream.path().trim_end_matches('/');
        target.set_path(&format!("{base}/{rest}"));
        let queries: Vec<&str> = [self.upstream.query(), query]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect();
        let joined = (!queries.is_empty()).then(|| queries.join("&"));
        target.set_query(joined.as_deref());
        target
    }

    /// Sends `request` to `target` and waits for the whole answer.
    ///
    /// The responder is called, without `await`, on the runtime that serves
    /// the capture server, so the call is made on a thread and a runtime of
    /// its own and this function blocks until it is over.
    fn ask(&self, target: Url, request: &Request) -> Result<Answer, ResponseTemplate> {
        let call = async {
            let response = self
                .client
                .request(request.method.clone(), target)
                .headers(forwarded(&request.headers))
                .body(request.body.clone())
                .send()
                .await
                .map_err(|error| Failure::of(&error, "the upstream could not be reached"))?;
            let status = response.status().as_u16();
            let headers = response.headers().clone();
            let body = response
                .bytes()
                .await
                .map_err(|error| Failure::of(&error, "the upstream's answer could not be read"))?;
            Ok::<_, Failure>(Answer {
                status,
                headers,
                body,
            })
        };
        let outcome = thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| {
                        Failure::unreachable("the runtime for the upstream call could not start")
                    })?;
                runtime.block_on(call)
            });
            worker.join().unwrap_or(Err(Failure::unreachable(
                "the upstream call ended abnormally",
            )))
        });
        outcome.map_err(|failure| {
            ResponseTemplate::new(failure.status)
                .set_body_string(format!("capture server: {}", failure.reason))
        })
    }
}

/// Why an upstream gave no answer, and the status that tells the caller.
struct Failure {
    status: u16,
    reason: &'static str,
}

impl Failure {
    /// A failed call: status 504 when `error` is a timeout, and status 502
    /// with `reason` otherwise.
    fn of(error: &reqwest::Error, reason: &'static str) -> Self {
        if error.is_timeout() {
            Self {
                status: GATEWAY_TIMEOUT,
                reason: "the upstream did not answer in time",
            }
        } else {
            Self::unreachable(reason)
        }
    }

    fn unreachable(reason: &'static str) -> Self {
        Self {
            status: BAD_GATEWAY,
            reason,
        }
    }
}

/// The request headers to pass on.
fn forwarded(headers: &HeaderMap) -> HeaderMap {
    headers
        .iter()
        .filter(|(name, _)| !is_listed(&NOT_FORWARDED, name))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

fn is_listed(list: &[&str], name: &HeaderName) -> bool {
    list.contains(&name.as_str())
}

/// The headers whose values are text, as `(name, value)` pairs.
fn text_headers(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(name, value)| {
            Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
        })
        .collect()
}
