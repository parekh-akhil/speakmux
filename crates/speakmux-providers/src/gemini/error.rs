//! Turns a Gemini answer that is not a success into a [`ProviderError`].
//!
//! The Interactions endpoint answers an error with
//! `{"error": {"code": "<snake_case>", "message": "..."}}` and the statuses
//! of <https://ai.google.dev/gemini-api/docs/api-errors>. The older
//! `generateContent` endpoint answered a wrong key with 400 and an
//! `ErrorInfo` whose `reason` is `API_KEY_INVALID`
//! (<https://ai.google.dev/gemini-api/docs/generate-content/api-errors>);
//! that form is still read as a rejected key until a live call shows which
//! one the Interactions endpoint sends.

use reqwest::header::HeaderMap;
use serde_json::Value;
use speakmux_core::speech::{ErrorKind, ProviderError};

use crate::upstream::{redact, retry_after};

/// The `reason` of the older endpoint's answer to a wrong key.
const KEY_INVALID: &str = "API_KEY_INVALID";

/// The kind of error for an answer with `status`, which is not a success,
/// when its body is `body`.
///
/// 401 (`authentication`), 403 (`permission_denied`) and a 400 that names
/// `API_KEY_INVALID` are `Auth`; 402 (`payment_required`) and 429
/// (`rate_limit_exceeded`, `quota_exceeded`, `too_many_requests`) are
/// `Quota`; 413 is `InputTooLarge`; any other 400 (`invalid_request`,
/// `failed_precondition`, `parameter_unknown`), 404 (`not_found`,
/// `model_not_found`) and 422 are `InvalidRequest`; every other status, among
/// them 500 (`api_error`), 503 (`service_unavailable`) and 504
/// (`deadline_exceeded`), is `Upstream`.
fn kind_of(status: u16, body: Option<&Value>) -> ErrorKind {
    match status {
        400 if body.is_some_and(names_a_wrong_key) => ErrorKind::Auth,
        401 | 403 => ErrorKind::Auth,
        402 | 429 => ErrorKind::Quota,
        413 => ErrorKind::InputTooLarge,
        400 | 404 | 422 => ErrorKind::InvalidRequest,
        _ => ErrorKind::Upstream,
    }
}

/// The error for an answer whose status is not a success.
///
/// The message is `error.message` of the body when it is a string, with
/// `credential` replaced wherever Google repeated it, and `HTTP <status>` for
/// any other body. Whatever the status, the error carries the wait of a
/// `retry-after` header that gives whole seconds; Google documents none, so it
/// is `None` until one is sent.
pub(super) fn from_status(
    status: u16,
    headers: &HeaderMap,
    body: &[u8],
    credential: &str,
) -> ProviderError {
    let parsed: Option<Value> = serde_json::from_slice(body).ok();
    let message = parsed
        .as_ref()
        .and_then(|parsed| parsed.pointer("/error/message")?.as_str())
        .map_or_else(
            || format!("HTTP {status}"),
            |message| redact(message, credential),
        );
    let error = ProviderError::new(kind_of(status, parsed.as_ref()), message).with_status(status);
    match retry_after(headers) {
        Some(wait) => error.with_retry_after(wait),
        None => error,
    }
}

/// Whether an error body is the older endpoint's answer to a wrong key: one
/// of its `error.details` has the `reason` `API_KEY_INVALID`.
fn names_a_wrong_key(body: &Value) -> bool {
    body.pointer("/error/details")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|detail| detail.get("reason").and_then(Value::as_str) == Some(KEY_INVALID))
}

/// The error for a successful answer the adapter cannot use. `message` is
/// fixed text: it never holds any part of the answer.
pub(super) fn invalid_response(status: u16, message: &'static str) -> ProviderError {
    ProviderError::new(ErrorKind::InvalidResponse, message).with_status(status)
}
