//! Turns a Gemini answer that is not a success into a [`ProviderError`].
//!
//! The Interactions endpoint answers an error with
//! `{"error": {"code": "<snake_case>", "message": "..."}}` and the statuses
//! of <https://ai.google.dev/gemini-api/docs/api-errors>. The older
//! `generateContent` endpoint answered a wrong key with 400 and an
//! `ErrorInfo` whose `reason` is `API_KEY_INVALID`
//! (<https://ai.google.dev/gemini-api/docs/generate-content/api-errors>);
//! A call made on 2026-12-19 with a key that does not exist showed that the
//! Interactions endpoint answers a wrong key in that older form, inside a JSON
//! array of one element: `[{"error": {...}}]`. Such an array is read as the
//! object it holds.

use reqwest::header::HeaderMap;
use serde_json::Value;
use speakmux_core::speech::{ErrorKind, ProviderError};

use crate::upstream::{redact, retry_after};

/// The `reason` of the older endpoint's answer to a wrong key.
const KEY_INVALID: &str = "API_KEY_INVALID";

/// The `code` of a 400 that Google sends when the account cannot be served
/// as it is: the free tier is not offered in the caller's region, or the
/// project needs billing.
const FAILED_PRECONDITION: &str = "failed_precondition";

/// The `status` the older endpoint gives the same refusal.
const FAILED_PRECONDITION_STATUS: &str = "FAILED_PRECONDITION";

/// The kind of error for an answer with `status`, which is not a success,
/// when its body is `body`.
///
/// 401 (`authentication`), 403 (`permission_denied`) and a 400 that names
/// `API_KEY_INVALID` are `Auth`; 402 (`payment_required`), a 400
/// `failed_precondition` and 429 (`rate_limit_exceeded`, `quota_exceeded`,
/// `too_many_requests`) are `Quota`; 413 is `InputTooLarge`; any other 400
/// (`invalid_request`, `parameter_unknown`), 404 (`not_found`,
/// `model_not_found`) and 422 are `InvalidRequest`; every other status, among
/// them 500 (`api_error`), 503 (`service_unavailable`) and 504
/// (`deadline_exceeded`), is `Upstream`.
///
/// Google answers 400 `failed_precondition` when the free tier is not
/// offered in the caller's region or the project needs billing. That is
/// about the account behind the key, as 402 `payment_required` is, not
/// about the request: as `Quota` it sets the key aside for a while and the
/// chain moves on to its next target, where `InvalidRequest` would end the
/// request.
fn kind_of(status: u16, body: Option<&Value>) -> ErrorKind {
    match status {
        400 if body.is_some_and(names_a_wrong_key) => ErrorKind::Auth,
        400 if body.is_some_and(needs_another_account) => ErrorKind::Quota,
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
    let parsed: Option<Value> = serde_json::from_slice(body).ok().map(unwrapped);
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

/// The error of an `error` event, `{"error": {"code", "message"}}`, which
/// comes in an answer that has begun and so has no status of its own.
///
/// The guide writes `code` as in an error body (`gateway_timeout`), the
/// reference as a URI that ends with it, so only what follows the last `/`
/// or `#` is read. A code that names no kind is `Upstream`. The message is
/// read as in [`from_status`].
pub(super) fn from_event(body: &Value, credential: &str) -> ProviderError {
    let field = |name: &str| {
        body.pointer(&format!("/error/{name}"))
            .and_then(Value::as_str)
    };
    let code = field("code").unwrap_or_default();
    let kind = match code.rsplit(['/', '#']).next().unwrap_or_default() {
        "authentication" | "permission_denied" => ErrorKind::Auth,
        "payment_required"
        | "rate_limit_exceeded"
        | "quota_exceeded"
        | "too_many_requests"
        | FAILED_PRECONDITION => ErrorKind::Quota,
        "invalid_request" | "parameter_unknown" | "not_found" | "model_not_found" => {
            ErrorKind::InvalidRequest
        }
        _ => ErrorKind::Upstream,
    };
    let message = field("message").map_or_else(
        || "the provider reported an error while it spoke".to_owned(),
        |message| redact(message, credential),
    );
    ProviderError::new(kind, message)
}

/// The object of a body that is a JSON array of one element, which is how
/// Google sent its answer to a wrong key on the live call; any other body as
/// it is.
fn unwrapped(body: Value) -> Value {
    match body {
        Value::Array(mut items) if items.len() == 1 => items.remove(0),
        other => other,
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

/// Whether an error body says the account cannot be served as it is: its
/// `error.code` is `failed_precondition`, or, in the older endpoint's shape,
/// its `error.status` is `FAILED_PRECONDITION`.
fn needs_another_account(body: &Value) -> bool {
    let field = |name: &str| {
        body.pointer(&format!("/error/{name}"))
            .and_then(Value::as_str)
    };
    field("code") == Some(FAILED_PRECONDITION)
        || field("status") == Some(FAILED_PRECONDITION_STATUS)
}

/// The error for a successful answer the adapter cannot use. `message` is
/// fixed text: it never holds any part of the answer.
pub(super) fn invalid_response(status: u16, message: &'static str) -> ProviderError {
    ProviderError::new(ErrorKind::InvalidResponse, message).with_status(status)
}
