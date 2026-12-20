//! Turns a Deepgram answer that is not a success into a [`ProviderError`].
//!
//! The statuses and the two shapes of an error body are those of
//! <https://developers.deepgram.com/docs/errors>. A failed send, the wait of
//! `retry-after` and redaction are shared with every HTTP adapter in
//! [`upstream`](crate::upstream).

use reqwest::header::HeaderMap;
use serde_json::Value;
use speakmux_core::speech::{ErrorKind, ProviderError};

use crate::upstream::{redact, retry_after};

/// The fields an error body may carry its message in, in the order they are
/// read: `err_msg` of the shape `{"err_code", "err_msg", "request_id"}`, then
/// `message` of the shape `{"category", "message", "details", "request_id"}`.
const MESSAGE_FIELDS: [&str; 2] = ["err_msg", "message"];

/// The kind of error for an answer with `status`, which is not a success.
///
/// 401 (`INVALID_AUTH`, `INSUFFICIENT_PERMISSIONS`) is `Auth`; 402
/// (`ASR_PAYMENT_REQUIRED`) and 429 are `Quota`; 413 is `InputTooLarge`; 400,
/// 403 and 404 are `InvalidRequest`. Deepgram answers 403 for a model the
/// project has no access to, which is also its answer to a model it does not
/// have (seen live on 2026-12-20): that is about the request, not the key,
/// so the key is not set aside for every other model.
/// 422 means that the upload was cut short, which says nothing against the
/// request, so it is `Upstream` with every other status.
fn kind_of(status: u16) -> ErrorKind {
    match status {
        401 => ErrorKind::Auth,
        402 | 429 => ErrorKind::Quota,
        413 => ErrorKind::InputTooLarge,
        400 | 403 | 404 => ErrorKind::InvalidRequest,
        _ => ErrorKind::Upstream,
    }
}

/// The error for an answer whose status is not a success.
///
/// The message is the first of [`MESSAGE_FIELDS`] that the body, read as a
/// JSON object, holds as a string, with `credential` replaced wherever
/// Deepgram repeated it, and `HTTP <status>` for any other body. Whatever the
/// status, the error carries the wait of a `retry-after` header that gives
/// whole seconds; Deepgram documents none, so it is `None` until one is sent.
pub(super) fn from_status(
    status: u16,
    headers: &HeaderMap,
    body: &[u8],
    credential: &str,
) -> ProviderError {
    let message = message_of(body).map_or_else(
        || format!("HTTP {status}"),
        |message| redact(&message, credential),
    );
    let error = ProviderError::new(kind_of(status), message).with_status(status);
    match retry_after(headers) {
        Some(wait) => error.with_retry_after(wait),
        None => error,
    }
}

/// The message of an error body, if it is a JSON object that holds one as
/// a string in a field Deepgram uses.
fn message_of(body: &[u8]) -> Option<String> {
    let parsed: Value = serde_json::from_slice(body).ok()?;
    MESSAGE_FIELDS
        .iter()
        .find_map(|field| parsed.get(field)?.as_str().map(str::to_owned))
}

/// The error for a successful answer the adapter cannot use. `message` is
/// fixed text: it never holds any part of the answer.
pub(super) fn invalid_response(status: u16, message: &'static str) -> ProviderError {
    ProviderError::new(ErrorKind::InvalidResponse, message).with_status(status)
}
