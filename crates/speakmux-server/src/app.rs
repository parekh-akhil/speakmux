//! The application: the state every request shares, the routes, and the
//! layers each request goes through.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use speakmux_core::config::ServerConfig;
use speakmux_core::routing::chain::{Chain, Direct};

use crate::auth::{GatewayKeys, require_key};
use crate::body::{limit_length, read_whole};
use crate::error::{ApiError, Code};
use crate::headers;
use crate::log::{Logging, log_request};
use crate::models::{self, MODELS, ONE_MODEL, unix_now};
use crate::stt::{TRANSCRIPTIONS, transcriptions};
use crate::tts::{SPEECH, speech};
use crate::voices::{VOICES, voices};

/// The path of the health check, which needs no key.
pub const HEALTH: &str = "/health";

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
    /// When the state was made, in seconds since 1970.
    started: u64,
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
            started: unix_now(),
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

    /// Every configured chain with its name, in the order of the names.
    pub(crate) fn chains(&self) -> impl Iterator<Item = (&str, &Chain)> {
        let chains = self.0.chains.iter();
        chains.map(|(name, chain)| (name.as_str(), chain))
    }

    /// Every `provider/model` served directly, in the order of the names.
    pub(crate) fn directs(&self) -> impl Iterator<Item = (&str, &Direct)> {
        let direct = self.0.direct.iter();
        direct.map(|(name, direct)| (name.as_str(), direct))
    }

    /// When the server started, in seconds since 1970.
    pub(crate) fn started(&self) -> u64 {
        self.0.started
    }

    /// The settings of `[server]`.
    #[must_use]
    pub fn server(&self) -> &ServerConfig {
        &self.0.server
    }

    /// `max_request_bytes` as a size this platform can hold.
    pub(crate) fn max_body(&self) -> usize {
        self.0.max_body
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
/// A request goes through, in order: the log lines of the request and its
/// attempts ([`log`](crate::log)), with the provider's own error text on
/// the attempt lines only while `log_provider_messages` is on,
/// the routing headers every answer carries ([`headers`](crate::headers)),
/// the gateway key check while authentication is on ([`auth`](crate::auth)),
/// the body limit, the reading of the body, then its route. A body whose
/// `Content-Length` is over `max_request_bytes` is refused with 413 before
/// it is read; a body sent without a length is held to the same limit as it
/// arrives, and every body must arrive within `body_read_timeout_ms` (408
/// otherwise). A path no route has gets 404 and a method its route does not
/// answer 405, both in the OpenAI error shape.
///
/// The endpoints: `GET /health`, `POST /v1/audio/transcriptions`
/// ([`stt`](crate::stt)), `POST /v1/audio/speech` ([`tts`](crate::tts)),
/// `GET /v1/models` and `GET /v1/models/{model}`
/// ([`models`](crate::models)), and `GET /v1/audio/voices`
/// ([`voices`](crate::voices)).
pub fn app(state: AppState) -> Router {
    let logging = Logging {
        provider_messages: state.server().log_provider_messages,
    };
    let mut router = Router::new()
        .route(HEALTH, get(health))
        .route(TRANSCRIPTIONS, post(transcriptions))
        .route(SPEECH, post(speech))
        .route(MODELS, get(models::list))
        .route(ONE_MODEL, get(models::one))
        .route(VOICES, get(voices))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(DefaultBodyLimit::max(state.0.max_body))
        .layer(middleware::from_fn_with_state(state.clone(), read_whole))
        .layer(middleware::from_fn_with_state(state.clone(), limit_length));
    if let Some(keys) = &state.0.keys {
        router = router.layer(middleware::from_fn_with_state(
            Arc::clone(keys),
            require_key,
        ));
    }
    router
        .layer(middleware::map_response(headers::always))
        .layer(middleware::from_fn_with_state(logging, log_request))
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
