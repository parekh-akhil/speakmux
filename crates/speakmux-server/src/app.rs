//! The application: the state every request shares, the routes, and the
//! layers each request goes through.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::header;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use speakmux_core::config::ServerConfig;
use speakmux_core::routing::chain::{Chain, Direct};

use crate::auth::{GatewayKeys, require_key};
use crate::error::{ApiError, Code};
use crate::headers;
use crate::log::log_request;
use crate::stt::{TRANSCRIPTIONS, transcriptions};

/// The path of the health check, which needs no key.
pub const HEALTH: &str = "/health";

const TOO_LARGE: &str = "the request body is larger than `max_request_bytes`";

/// What every request of a running server shares: the chains built at
/// start, the gateway keys and the server settings. Cloning it is cheap:
/// the clones share one value.
#[derive(Clone)]
pub struct AppState(Arc<Shared>);

struct Shared {
    chains: BTreeMap<String, Chain>,
    direct: BTreeMap<String, Direct>,
    keys: Option<Arc<GatewayKeys>>,
    server: ServerConfig,
    max_body: usize,
}

impl AppState {
    /// A state with the configured `chains` by name, the `direct` chains by
    /// `provider/model`, the gateway `keys` (`None` while authentication is
    /// off), the `server` settings, and `max_body`, `max_request_bytes` of
    /// `server` as a size this platform can hold.
    pub(crate) fn new(
        chains: BTreeMap<String, Chain>,
        direct: BTreeMap<String, Direct>,
        keys: Option<GatewayKeys>,
        server: ServerConfig,
        max_body: usize,
    ) -> Self {
        Self(Arc::new(Shared {
            chains,
            direct,
            keys: keys.map(Arc::new),
            server,
            max_body,
        }))
    }

    /// The configured chain named `name`.
    #[must_use]
    pub fn chain(&self, name: &str) -> Option<&Chain> {
        self.0.chains.get(name)
    }

    /// The direct chains of `name`, a `provider/model` a request may name.
    #[must_use]
    pub fn direct(&self, name: &str) -> Option<&Direct> {
        self.0.direct.get(name)
    }

    /// The settings of `[server]`.
    #[must_use]
    pub fn server(&self) -> &ServerConfig {
        &self.0.server
    }
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("chains", &self.0.chains.keys().collect::<Vec<_>>())
            .field("direct", &self.0.direct.keys().collect::<Vec<_>>())
            .field("keys", &self.0.keys)
            .field("server", &self.0.server)
            .finish()
    }
}

/// The application of `state`.
///
/// A request goes through, in order: the request log line ([`log`](crate::log)),
/// the routing headers every answer carries ([`headers`](crate::headers)),
/// the gateway key check while authentication is on ([`auth`](crate::auth)),
/// the body limit, then its route. A body whose `Content-Length` is over
/// `max_request_bytes` is refused with 413 before it is read; a body sent
/// without a length is held to the same limit by every extractor that reads
/// it. A path no route has gets 404 and a method its route does not answer
/// 405, both in the OpenAI error shape.
///
/// The endpoints: `GET /health` and `POST /v1/audio/transcriptions`
/// ([`stt`](crate::stt)).
pub fn app(state: AppState) -> Router {
    let mut router = Router::new()
        .route(HEALTH, get(health))
        .route(TRANSCRIPTIONS, post(transcriptions))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(DefaultBodyLimit::max(state.0.max_body))
        .layer(middleware::from_fn_with_state(state.clone(), limit_body));
    if let Some(keys) = &state.0.keys {
        router = router.layer(middleware::from_fn_with_state(
            Arc::clone(keys),
            require_key,
        ));
    }
    router
        .layer(middleware::map_response(headers::always))
        .layer(middleware::from_fn(log_request))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn not_found() -> ApiError {
    ApiError::of(Code::NotFound)
}

async fn method_not_allowed() -> ApiError {
    ApiError::of(Code::MethodNotAllowed)
}

/// Refuses a request whose `Content-Length` is over `max_request_bytes`
/// before its body is read.
async fn limit_body(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let length = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if length.is_some_and(|length| length > state.0.server.max_request_bytes) {
        return ApiError::new(Code::InputTooLarge, TOO_LARGE).into_response();
    }
    next.run(request).await
}
