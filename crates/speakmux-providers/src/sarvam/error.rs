//! Turns a Sarvam answer that is not a success into a [`ProviderError`].
//!
//! The statuses and the body, `{"error": {"message", "code", "request_id"}}`,
//! are those of
//! <https://docs.sarvam.ai/api/getting-started/errors-troubleshooting>, read
//! on 2026-12-31.

use reqwest::header::HeaderMap;
use serde_json::Value;
use speakmux_core::speech::{ErrorKind, ProviderError};

use crate::upstream::{redact, retry_after};

/// The kind of error for an answer with `status`, which is not a success.
///
/// 403 (`invalid_api_key_error`, which Sarvam sends for a missing or unknown
/// key) and 401 are `Auth`; 402 (`insufficient_quota_error`, no credit) and
/// 429 are `Quota`; 413 is `InputTooLarge`; 400, 404 and 422 are
/// `InvalidRequest`; every other status is `Upstream`.
///
/// Sarvam has one code, `invalid_request_error`, for every bad request, so a
/// clip that is too long, a format it cannot read and a language it does not
/// have cannot be told apart from a wrong field.
fn kind_of(status: u16) -> ErrorKind {
    match status {
        401 | 403 => ErrorKind::Auth,
        402 | 429 => ErrorKind::Quota,
        413 => ErrorKind::InputTooLarge,
        400 | 404 | 422 => ErrorKind::InvalidRequest,
        _ => ErrorKind::Upstream,
    }
}

/// The error for an answer whose status is not a success.
///
/// The message is the body's `error.message`, with `credential` replaced
/// wherever Sarvam repeated it, and `HTTP <status>` for any other body. The
/// error carries the wait of a `retry-after` header that gives whole seconds.
pub(super) fn from_status(
    status: u16,
    headers: &HeaderMap,
    body: &[u8],
    credential: &str,
) -> ProviderError {
    let parsed: Value = serde_json::from_slice(body).unwrap_or_default();
    let message = parsed
        .pointer("/error/message")
        .and_then(Value::as_str)
        .map_or_else(
            || format!("HTTP {status}"),
            |message| redact(message, credential),
        );
    let error = ProviderError::new(kind_of(status), message).with_status(status);
    match retry_after(headers) {
        Some(wait) => error.with_retry_after(wait),
        None => error,
    }
}

/// The error for a successful answer the adapter cannot use. `message` is
/// fixed text: it never holds any part of the answer.
pub(super) fn invalid_response(status: u16, message: &'static str) -> ProviderError {
    ProviderError::new(ErrorKind::InvalidResponse, message).with_status(status)
}
