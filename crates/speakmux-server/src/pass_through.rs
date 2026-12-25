//! A provider's own API, reached through the gateway with a gateway key:
//! `/passthrough/<provider entry>/<the provider's path>`.
//!
//! It is off until `passthrough` of the provider entry turns it on, and with
//! authentication on the gateway key needs leave too: a key of
//! `[server.auth]` has it, an access key is given it. What may be called and
//! what leaves is decided in one place, [`speakmux_providers::pass_through`];
//! this module takes the request, sends the answer on while it arrives, and
//! notes the call.
//!
//! A call here is the provider's from its path to its answer: no chain, no
//! fallback, no second try, no cost. The body is read whole first, within
//! `max_request_bytes`, as for every other request. The answer must begin
//! within `direct_deadline_ms`, and after that no pause may be longer than
//! `idle_timeout_ms` of `[streaming]`; an answer that breaks off closes the
//! connection without the end of the body, so that the app does not take a
//! part for the whole. The call to the provider ends when the app leaves.
//!
//! An answer of a provider comes from the gateway's address, where the web
//! page lives, so each carries [`POLICY`] and `nosniff`: a browser that opens
//! one runs nothing of it.

use axum::extract::{Request, State};
use axum::http::Method;
use axum::http::header::{self, HeaderName, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::{Extension, body};
use bytes::Bytes;
use speakmux_core::speech::{ErrorKind, ProviderError};
use speakmux_providers::pass_through::{Answer, Refusal, answer_headers};
use speakmux_store::passed::PassedCall;
use speakmux_store::usage::{CLIENT_CLOSED, OK, STREAM_BROKEN};
use tokio::sync::{mpsc, oneshot};

use crate::access::App;
use crate::app::AppState;
use crate::auth::MayPass;
use crate::ending::Complete;
use crate::error::{ApiError, Code};
use crate::host::own_origin;
use crate::log::{Arrival, Line};
use crate::models::unix_now;
use crate::streamed::{self, BrokeOff};
use crate::waiting::Waiting;

/// The route of a provider's own API.
pub(crate) const PASS_THROUGH: &str = "/passthrough/{provider}/{*path}";

/// What the path of every such request starts with.
const PREFIX: &str = "/passthrough/";

/// What a browser may do with a provider's answer: nothing.
const POLICY: &str = "default-src 'none'; frame-ancestors 'none'; sandbox";

const NO_PROVIDER: &str = "no provider of this name passes calls through: check the name after \
                           `/passthrough/` and `passthrough` of the provider in the settings";
const NO_ENDPOINT: &str = "this provider entry does not reach that method and path: \
                           `passthrough = \"speech\"` reaches its speech endpoints and its list \
                           of models";
const BAD_PATH: &str = "the provider's path is not plain: it may not hold `..`, an empty part or \
                        an encoded slash";
const KEY_IN_QUERY: &str = "the address may not carry a key or set headers: send the gateway key \
                            in a header";
const NO_WEBSOCKET: &str = "pass-through does not open WebSockets: use `/v1/realtime` for live \
                            transcription";
const NO_ANSWER: &str = "the call to the provider failed; the gateway's log says why";
const TOO_SLOW: &str = "the provider did not begin its answer within `direct_deadline_ms`";

/// Whether `path` is one of a provider's own API, which is never the web
/// page's.
pub(crate) fn is_pass_through(path: &str) -> bool {
    path == "/passthrough" || path.starts_with(PREFIX)
}

/// What a call was, for the log. It holds nothing the app wrote but its size.
#[derive(Debug, Clone)]
pub(crate) struct Passed {
    /// The provider entry.
    pub(crate) service: String,
    /// The endpoint, with the parts an app chooses unfilled.
    pub(crate) endpoint: &'static str,
    /// Why the call had no answer to pass on, in the gateway's words.
    pub(crate) failure: Option<String>,
    bytes_in: u64,
    bytes_out: u64,
}

impl Passed {
    /// The row of the call, which ended now as `line` says.
    pub(crate) fn row(
        &self,
        line: &Line,
        method: &str,
        latency_ms: u64,
        app: Option<App>,
    ) -> PassedCall {
        let status = line.status;
        let outcome = match (line.cut_short, line.code) {
            (Some(why), _) => why.to_owned(),
            (None, Some(code)) => code.as_str().to_owned(),
            (None, None) if status.is_client_error() || status.is_server_error() => {
                format!("status_{}", status.as_u16())
            }
            (None, None) => OK.to_owned(),
        };
        let (app_key, app) = match app {
            Some(App::Key(id)) => (Some(id), None),
            Some(App::File(name)) => (None, Some(name)),
            None => (None, None),
        };
        PassedCall {
            at: unix_now(),
            service: self.service.clone(),
            method: method.to_owned(),
            endpoint: self.endpoint.to_owned(),
            status: status.as_u16(),
            outcome,
            latency_ms,
            bytes_in: self.bytes_in,
            bytes_out: self.bytes_out,
            app_key,
            app,
        }
    }
}

/// Answers one call to a provider's own API.
pub(crate) async fn pass_through(
    State(state): State<AppState>,
    Extension(arrival): Extension<Arrival>,
    request: Request,
) -> Response {
    let mut answer = match call(&state, arrival, request).await {
        Ok(answer) => answer,
        Err(error) => error.into_response(),
    };
    let headers = answer.headers_mut();
    let mut set = |name: HeaderName, value| headers.insert(name, HeaderValue::from_static(value));
    set(header::CONTENT_SECURITY_POLICY, POLICY);
    set(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    answer
}

async fn call(state: &AppState, arrival: Arrival, request: Request) -> Result<Response, ApiError> {
    let (parts, body) = request.into_parts();
    // First of all, so that a key without leave learns nothing of the
    // providers.
    if state.asks_for_keys() && parts.extensions.get::<MayPass>().is_none() {
        return Err(ApiError::of(Code::PassthroughNotAllowed));
    }
    // Without keys, any program of this computer may call, and no web page:
    // older browsers say where a page is from in `Origin` alone.
    if !state.asks_for_keys() && !own_origin(&parts.headers) {
        return Err(ApiError::of(Code::ForbiddenHost));
    }
    if !is_served(&parts.method) {
        return Err(ApiError::of(Code::MethodNotAllowed));
    }
    if parts.headers.contains_key(header::UPGRADE) {
        return Err(ApiError::new(Code::UnsupportedCapability, NO_WEBSOCKET));
    }
    // The path as it was written: a decoded one could say something else.
    let (entry, path) = parts
        .uri
        .path()
        .strip_prefix(PREFIX)
        .and_then(|rest| {
            rest.split_once('/')
                .map(|(entry, _)| rest.split_at(entry.len()))
        })
        .ok_or_else(|| ApiError::of(Code::NotFound))?;
    let provider = state
        .passing(entry)
        .ok_or_else(|| ApiError::new(Code::NotFound, NO_PROVIDER))?;
    let found = provider
        .find(&parts.method, path, parts.uri.query())
        .map_err(|refusal| match refusal {
            Refusal::Path => ApiError::new(Code::NotFound, BAD_PATH),
            Refusal::Endpoint => ApiError::new(Code::NotFound, NO_ENDPOINT),
            Refusal::Query => ApiError::new(Code::InvalidRequest, KEY_IN_QUERY),
        })?;
    // Read whole and within the limit before this route sees it.
    let body = body::to_bytes(body, state.max_body())
        .await
        .map_err(|_| ApiError::of(Code::InvalidRequest))?;

    let mut passed = Passed {
        service: entry.to_owned(),
        endpoint: found.endpoint,
        failure: None,
        bytes_in: size(&body),
        bytes_out: 0,
    };
    let waiting = Waiting::passing(state, arrival, passed.clone());
    let sending = provider.send(found, &parts.headers, body);
    let sent = tokio::time::timeout(state.server().direct_deadline(), sending).await;
    waiting.answered();
    let failed = match sent {
        Ok(Ok((answer, used))) => {
            let headers = answer_headers(answer.headers(), used);
            let status = answer.status();
            let (sender, over, mut response) = streamed::open();
            *response.status_mut() = status;
            *response.headers_mut() = headers;
            response.extensions_mut().insert(passed);
            tokio::spawn(send_on(state.clone(), answer, sender, over));
            return Ok(response);
        }
        Ok(Err(error)) => error,
        Err(_) => ProviderError::new(ErrorKind::Timeout, TOO_SLOW),
    };
    passed.failure = Some(failed.message().to_owned());
    let mut response = ApiError::new(Code::of_kind(failed.kind()), NO_ANSWER).into_response();
    response.extensions_mut().insert(passed);
    Ok(response)
}

/// Whether the method is one a provider's API has. `CONNECT` and `TRACE`, and
/// any other, are for proxies and tests of them.
fn is_served(method: &Method) -> bool {
    [
        Method::GET,
        Method::POST,
        Method::PUT,
        Method::PATCH,
        Method::DELETE,
        Method::HEAD,
    ]
    .contains(method)
}

fn size(bytes: &Bytes) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

/// Sends the body of `answer` to `sender` as it arrives, until it ends or the
/// app leaves, then says how it went. Dropping `answer` ends the call.
async fn send_on(
    state: AppState,
    mut answer: Answer,
    sender: mpsc::Sender<Result<Bytes, BrokeOff>>,
    over: oneshot::Sender<Complete>,
) {
    let mut bytes_out = 0;
    let cut_short = tokio::select! {
        biased;
        () = sender.closed() => Some(CLIENT_CLOSED),
        cut_short = pieces(&state, &mut answer, &sender, &mut bytes_out) => cut_short,
    };
    drop(answer);
    // Nobody waits only when the server stops.
    let _ = over.send(Box::new(move |line| {
        line.cut_short = cut_short;
        if let Some(passed) = &mut line.passed {
            passed.bytes_out = bytes_out;
        }
    }));
}

/// Sends the pieces of `answer`, and gives why it was not completed.
async fn pieces(
    state: &AppState,
    answer: &mut Answer,
    sender: &mpsc::Sender<Result<Bytes, BrokeOff>>,
    bytes_out: &mut u64,
) -> Option<&'static str> {
    let idle = state.config().streaming.idle_timeout();
    loop {
        match tokio::time::timeout(idle, answer.chunk()).await {
            Ok(Ok(Some(piece))) => {
                let length = size(&piece);
                if sender.send(Ok(piece)).await.is_err() {
                    return Some(CLIENT_CLOSED);
                }
                *bytes_out = bytes_out.saturating_add(length);
            }
            Ok(Ok(None)) => return None,
            Ok(Err(_)) | Err(_) => {
                let _ = sender.send(Err(BrokeOff)).await;
                return Some(STREAM_BROKEN);
            }
        }
    }
}
