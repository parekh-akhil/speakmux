//! `GET /metrics`, and who may read it.
//!
//! The numbers name the owner's routes and say what they cost, so an app's
//! key does not open them. Without a `key` in `[metrics]` only a program on
//! this computer is answered, by the rule of the admin API without
//! `allow_remote`; with one, any computer that sends it as `Authorization:
//! Bearer`, compared in constant time as the gateway keys are.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};

use super::{Now, text};
use crate::admin::from_this_computer;
use crate::app::AppState;
use crate::auth::{GatewayKeys, bearer};
use crate::error::{ApiError, Code};

const NOT_LOCAL: &str = "the metrics are answered only on this computer: to read them from \
                         another one, set `key` in `[metrics]`";
const NO_VALID_KEY: &str = "the request has no valid key for the metrics: send the one that `key` \
                            in `[metrics]` names as `Authorization: Bearer <key>`; the key of an \
                            app is another one";

/// Who may read the numbers.
#[derive(Clone, Default)]
pub(crate) struct Door(Option<Arc<GatewayKeys>>);

impl Door {
    /// Only who sends one of `keys`; for `None`, only this computer.
    pub(crate) fn new(keys: Option<GatewayKeys>) -> Self {
        Self(keys.map(Arc::new))
    }

    fn lets(&self, request: &Request) -> Result<(), ApiError> {
        match &self.0 {
            Some(keys) => bearer(request.headers())
                .is_some_and(|sent| keys.admits(sent))
                .then_some(())
                .ok_or_else(|| ApiError::new(Code::InvalidApiKey, NO_VALID_KEY)),
            None => from_this_computer(request)
                .then_some(())
                .ok_or_else(|| ApiError::new(Code::ForbiddenHost, NOT_LOCAL)),
        }
    }
}

/// Answers with the numbers now.
pub(crate) async fn read(State(state): State<AppState>, request: Request) -> Response {
    let Some((metrics, door)) = state.metrics() else {
        return ApiError::of(Code::NotFound).into_response();
    };
    if let Err(error) = door.lets(&request) {
        return error.into_response();
    }
    let body = text::text(&metrics.snapshot(Now::of(&state)));
    let headers = [
        (header::CONTENT_TYPE, text::CONTENT_TYPE),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (headers, body).into_response()
}

impl Now {
    /// What `state` says of now.
    pub(crate) fn of(state: &AppState) -> Self {
        Self {
            sessions: state.sessions().open(),
            dropped: state.usage().map_or(0, crate::usage::UsageLog::dropped),
        }
    }
}
