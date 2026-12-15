//! The answer of a request sent to a chain, or of one whose model named
//! none: its routing headers ([`headers`]), its `Retry-After` and what the
//! log keeps of it ([`log`](crate::log)).

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::trace::{ChainError, Routed};
use tokio::time::Instant;

use crate::error::ApiError;
use crate::{headers, log};

/// `response`, the answer a target of the chain gave to a request that
/// named `model`, with its routing headers.
pub(crate) fn answered<T>(response: Response, model: &str, routed: &Routed<T>) -> Response {
    let mut response = headers::answered(response, routed);
    log::keep(&mut response, model, &routed.attempts);
    response
}

/// `answer`, the error answer of a request that named `model` and that
/// `chain` did not answer, `error` being how the chain ended: with the
/// attempts header and, on 429 and 503, `Retry-After` when the chain knows
/// when a target cooling down for quota is called again
/// ([`Chain::quota_cooldown_end`]), in whole seconds rounded up. Without
/// such a target the header is left out.
pub(crate) fn failed(chain: &Chain, model: &str, error: &ChainError, answer: ApiError) -> Response {
    let mut response = headers::tried(answer.into_response(), error.attempts());
    let status = response.status();
    if status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE {
        let now = Instant::now();
        if let Some(until) = chain.quota_cooldown_end(now) {
            let wait = until.saturating_duration_since(now);
            let seconds = wait.as_secs() + u64::from(wait.subsec_nanos() > 0);
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
    }
    log::keep(&mut response, model, error.attempts());
    response
}

/// `answer`, the error answer of a request that named `model`, which no
/// chain of its endpoint serves: nothing was tried.
pub(crate) fn unrouted(model: &str, answer: ApiError) -> Response {
    let mut response = answer.into_response();
    log::keep(&mut response, model, &[]);
    response
}
