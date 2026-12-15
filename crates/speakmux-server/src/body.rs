//! The body of a request: read whole before a route that takes one sees it,
//! within `max_request_bytes` and `body_read_timeout_ms`, and never kept
//! for any other answer.

use std::future::poll_fn;
use std::pin::Pin;
use std::time::Duration;

use axum::body::{Body, HttpBody};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};
use tokio::time::{Instant, timeout_at};

use crate::app::AppState;
use crate::error::{ApiError, Code};

const TOO_LARGE: &str = "the request body is larger than `max_request_bytes`";
const TOO_SLOW: &str = "the request body did not all arrive within `body_read_timeout_ms`";
const UNREADABLE: &str = "the request body could not be read";

/// The longest time the rest of a body nobody wants is read for, before its
/// connection is closed.
pub(crate) const MAX_DRAIN_TIME: Duration = Duration::from_secs(1);

/// Reads the body of `request` whole, then hands the request on with the
/// body read.
///
/// A body sent without `Content-Length` is held to `max_request_bytes` as
/// it arrives: one that goes past it gets 413 `input_too_large`. A body
/// that has not all arrived within `body_read_timeout_ms` gets 408
/// `request_timeout`, so a client that declares a body and stops sending it
/// cannot hold a connection; and one the connection cannot deliver, such
/// as broken chunks, gets 400 `invalid_request`. Each answer closes the
/// connection; a 413 or 408 does it as [`unread`] says.
pub(crate) async fn read_whole(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let (parts, mut body) = request.into_parts();
    let reading = read(&mut body, state.max_body());
    let read = tokio::time::timeout(state.server().body_read_timeout(), reading).await;
    let refusal = match read {
        Ok(Ok(bytes)) => {
            let request = Request::from_parts(parts, Body::from(bytes));
            return next.run(request).await;
        }
        Ok(Err(error)) if error.code() != Code::InputTooLarge => return error.into_response(),
        Ok(Err(error)) => error,
        Err(_) => ApiError::new(Code::RequestTimeout, TOO_SLOW),
    };
    unread(refusal.into_response(), body, state.drain_time())
}

/// The bytes of `body`, as long as they are no more than `limit`.
async fn read(body: &mut Body, limit: usize) -> Result<Bytes, ApiError> {
    let mut read = BytesMut::new();
    while let Some(frame) = poll_fn(|context| Pin::new(&mut *body).poll_frame(context)).await {
        let frame = frame.map_err(|_| ApiError::new(Code::InvalidRequest, UNREADABLE))?;
        // A frame of trailers holds no part of the body.
        if let Ok(data) = frame.into_data() {
            if read.len().saturating_add(data.len()) > limit {
                return Err(ApiError::new(Code::InputTooLarge, TOO_LARGE));
            }
            read.extend_from_slice(&data);
        }
    }
    Ok(read.freeze())
}

/// Refuses a request whose `Content-Length` is over `max_request_bytes`
/// before its body is read, as [`unread`] says.
pub(crate) async fn limit_length(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let length = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if length.is_some_and(|length| length > state.server().max_request_bytes) {
        let answer = ApiError::new(Code::InputTooLarge, TOO_LARGE).into_response();
        return unread(answer, request.into_body(), state.drain_time());
    }
    next.run(request).await
}

/// Runs `request` without its body, for a route that takes none: the body
/// is never held in memory, and what the client sends of it is thrown away
/// as [`unread`] says.
pub(crate) async fn set_aside(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let (parts, body) = request.into_parts();
    let request = Request::from_parts(parts, Body::empty());
    unread(next.run(request).await, body, state.drain_time())
}

/// `answer`, given to a request whose `body` was not read whole. When some
/// of the body is left, the answer says `Connection: close`, and the rest is
/// read and thrown away while the answer goes out; a request without a body
/// gets `answer` as it is.
///
/// A client that writes its whole body before it reads would otherwise
/// often see the connection reset, losing the answer, when the server
/// closes with the body unread. So the connection is closed only once the
/// body has ended or `time` ([`AppState::drain_time`]) has passed, however
/// many bytes come until then. A client still sending after that may see a
/// reset.
pub(crate) fn unread(mut answer: Response, body: Body, time: Duration) -> Response {
    if !body.is_end_stream() {
        tokio::spawn(discard(body, time));
        answer
            .headers_mut()
            .insert(header::CONNECTION, HeaderValue::from_static("close"));
    }
    answer
}

/// Reads `body` until it ends or fails or `time` is over, dropping each
/// piece before the next is read.
async fn discard(mut body: Body, time: Duration) {
    let over = Instant::now() + time;
    // The clock is read for every piece as well: a timer alone does not end
    // a loop whose next piece is always there already.
    while Instant::now() < over {
        let frame = poll_fn(|context| Pin::new(&mut body).poll_frame(context));
        let Ok(Some(Ok(_))) = timeout_at(over, frame).await else {
            return;
        };
    }
}

#[cfg(test)]
#[path = "body_tests.rs"]
mod tests;
