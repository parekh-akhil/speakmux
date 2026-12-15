//! The body of a request, read whole before its route sees it, within
//! `max_request_bytes` and `body_read_timeout_ms`.

use std::future::poll_fn;
use std::pin::Pin;
use std::time::Duration;

use axum::body::{Body, HttpBody};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};

use crate::app::AppState;
use crate::error::{ApiError, Code};

const TOO_LARGE: &str = "the request body is larger than `max_request_bytes`";
const TOO_SLOW: &str = "the request body did not all arrive within `body_read_timeout_ms`";
const UNREADABLE: &str = "the request body could not be read";

/// The longest time the rest of a refused body is read for, before its
/// connection is closed.
const DRAIN_TIME: Duration = Duration::from_secs(1);

/// Reads the body of `request` whole, then hands the request on with the
/// body read.
///
/// A body sent without `Content-Length` is held to `max_request_bytes` as
/// it arrives: one that goes past it gets 413 `input_too_large`. A body
/// that has not all arrived within `body_read_timeout_ms` gets 408
/// `request_timeout`, so a client that declares a body and stops sending it
/// cannot hold a connection; and one the connection cannot deliver, such
/// as broken chunks, gets 400 `invalid_request`. Each answer closes the
/// connection; a 413 or 408 does it as [`refused`] says.
pub(crate) async fn read_whole(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let (parts, mut body) = request.into_parts();
    let reading = read(&mut body, state.max_body());
    let read = tokio::time::timeout(state.server().body_read_timeout(), reading).await;
    match read {
        Ok(Ok(bytes)) => {
            next.run(Request::from_parts(parts, Body::from(bytes)))
                .await
        }
        Ok(Err(error)) if error.code() == Code::InputTooLarge => refused(error, body, &state),
        Ok(Err(error)) => error.into_response(),
        Err(_) => refused(ApiError::new(Code::RequestTimeout, TOO_SLOW), body, &state),
    }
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
/// before its body is read, as [`refused`] says.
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
        let answer = ApiError::new(Code::InputTooLarge, TOO_LARGE);
        return refused(answer, request.into_body(), &state);
    }
    next.run(request).await
}

/// `answer`, the refusal of a request whose body was not read whole, with
/// `Connection: close`; the rest of `body` is read and thrown away while
/// the answer goes out.
///
/// A client that writes its whole body before it reads would otherwise
/// often see the connection reset, losing the answer, when the server
/// closes with the body unread. So the connection is closed only once the
/// body has ended or [`DRAIN_TIME`] (or `body_read_timeout_ms` when that is
/// shorter) has passed. No more than `max_request_bytes` further bytes are
/// read in that time. A client still sending after that may see a reset.
fn refused(answer: ApiError, body: Body, state: &AppState) -> Response {
    let time = state.server().body_read_timeout().min(DRAIN_TIME);
    let limit = state.max_body();
    tokio::spawn(async move {
        // Running out of time ends the draining as the other limits do.
        let _ = tokio::time::timeout(time, discard(body, limit)).await;
    });
    let mut response = answer.into_response();
    response
        .headers_mut()
        .insert(header::CONNECTION, HeaderValue::from_static("close"));
    response
}

/// Reads `body` until it ends or fails, keeping nothing. Once it has given
/// more than `limit` bytes it is read no further but still held, which keeps
/// the connection open: closing at once would reset it, and a client could
/// lose an answer it has not read yet. The caller bounds the time.
async fn discard(mut body: Body, limit: usize) {
    let mut left = limit;
    while let Some(Ok(frame)) = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await {
        if let Ok(data) = frame.into_data() {
            if data.len() > left {
                return std::future::pending().await;
            }
            left -= data.len();
        }
    }
}
