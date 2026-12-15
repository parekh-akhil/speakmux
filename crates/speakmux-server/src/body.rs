//! The body of a request, read whole before its route sees it, within
//! `max_request_bytes` and `body_read_timeout_ms`.

use std::future::poll_fn;
use std::pin::Pin;

use axum::body::{Body, HttpBody};
use axum::extract::{Request, State};
use axum::http::header;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};

use crate::app::AppState;
use crate::error::{ApiError, Code};

const TOO_LARGE: &str = "the request body is larger than `max_request_bytes`";
const TOO_SLOW: &str = "the request body did not all arrive within `body_read_timeout_ms`";
const UNREADABLE: &str = "the request body could not be read";

/// Reads the body of `request` whole, then hands the request on with the
/// body read.
///
/// A body sent without `Content-Length` is held to `max_request_bytes` as
/// it arrives: one that goes past it gets 413 `input_too_large`. A body
/// that has not all arrived within `body_read_timeout_ms` gets 408
/// `request_timeout`, so a client that declares a body and stops sending it
/// cannot hold a connection; and one the connection cannot deliver, such
/// as broken chunks, gets 400 `invalid_request`. Each answer closes the
/// connection, since the rest of its body is not read.
pub(crate) async fn read_whole(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let (parts, body) = request.into_parts();
    let reading = read(body, state.max_body());
    let read = tokio::time::timeout(state.server().body_read_timeout(), reading).await;
    match read {
        Ok(Ok(bytes)) => {
            next.run(Request::from_parts(parts, Body::from(bytes)))
                .await
        }
        Ok(Err(error)) => error.into_response(),
        Err(_) => ApiError::new(Code::RequestTimeout, TOO_SLOW).into_response(),
    }
}

/// The bytes of `body`, as long as they are no more than `limit`.
async fn read(mut body: Body, limit: usize) -> Result<Bytes, ApiError> {
    let mut read = BytesMut::new();
    while let Some(frame) = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await {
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
/// before its body is read.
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
        return ApiError::new(Code::InputTooLarge, TOO_LARGE).into_response();
    }
    next.run(request).await
}
