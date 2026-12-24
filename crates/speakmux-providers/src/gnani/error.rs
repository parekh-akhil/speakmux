//! Turns a Gnani answer that is not a success into a [`ProviderError`].
//!
//! The statuses, codes and the six shapes of an error body are those of
//! <https://docs.gnani.ai/api/introduction/errors>, read on 2026-12-21:
//!
//! - the envelope `{"success": false, "error": {"type", "message"}}` of
//!   speech to text;
//! - the validation list `{"detail": [{"type", "loc", "msg"}]}` of a 422;
//! - the gateway's `{"detail": {"error_code", "message", "status_code"}}` of a
//!   401, 403 or 429;
//! - the timeout `{"error": "Gateway Timeout", "code", "message"}` of a 504;
//! - the batch shape `{"error": "<code>", "message"}`;
//! - the flat `{"success": false, "message", "status_code"}` of speech.
//!
//! A failed send, the wait of `retry-after` and redaction are shared with
//! every HTTP adapter in [`upstream`](crate::upstream).

use reqwest::header::HeaderMap;
use serde_json::Value;
use speakmux_core::speech::{ErrorKind, ProviderError};

use crate::upstream::{redact, retry_after};

/// The kind of error for an answer with `status`, which is not a success,
/// and whose body names `code`, when it names one.
///
/// 401 (`MISSING_API_KEY`, `INVALID_API_KEY`) and 403 (`SCOPE_NOT_ALLOWED`, a
/// key that may not use the service) are `Auth`; 402, no credit, and 429
/// (`RATE_LIMITED`) are `Quota`. A 400 is read by its code:
/// `MAX_AUDIO_DURATION_EXCEEDED` is `InputTooLarge`;
/// `UNSUPPORTED_AUDIO_FORMAT` and `AUDIO_CONVERSION_ERROR` are
/// `UnsupportedFormat`; `INVALID_LANGUAGE_CODE` and
/// `MODEL_UNSUPPORTED_LANGUAGE` are `UnsupportedLanguage`; any other is
/// `InvalidRequest`, as is a 422. 500, 503, 504 and every other status are
/// `Upstream`.
fn kind_of(status: u16, code: Option<&str>) -> ErrorKind {
    match status {
        401 | 403 => ErrorKind::Auth,
        402 | 429 => ErrorKind::Quota,
        400 => match code {
            Some("MAX_AUDIO_DURATION_EXCEEDED") => ErrorKind::InputTooLarge,
            Some("UNSUPPORTED_AUDIO_FORMAT" | "AUDIO_CONVERSION_ERROR") => {
                ErrorKind::UnsupportedFormat
            }
            Some("INVALID_LANGUAGE_CODE" | "MODEL_UNSUPPORTED_LANGUAGE") => {
                ErrorKind::UnsupportedLanguage
            }
            _ => ErrorKind::InvalidRequest,
        },
        422 => ErrorKind::InvalidRequest,
        _ => ErrorKind::Upstream,
    }
}

/// The error for an answer whose status is not a success.
///
/// The message is the one the body holds in whichever of the six shapes it
/// has, with `credential` replaced wherever Gnani repeated it, and
/// `HTTP <status>` for any other body. Whatever the status, the error
/// carries the wait of a `retry-after` header that gives whole seconds;
/// Gnani says it sends none today, so it is `None` until one is sent.
pub(super) fn from_status(
    status: u16,
    headers: &HeaderMap,
    body: &[u8],
    credential: &str,
) -> ProviderError {
    let read = read(body);
    let code = read.as_ref().and_then(|read| read.code.as_deref());
    let message = read
        .as_ref()
        .and_then(|read| read.message.as_deref())
        .map_or_else(
            || format!("HTTP {status}"),
            |message| redact(message, credential),
        );
    let error = ProviderError::new(kind_of(status, code), message).with_status(status);
    match retry_after(headers) {
        Some(wait) => error.with_retry_after(wait),
        None => error,
    }
}

/// The error of an `error` event, which comes in an answer that has begun
/// and so has no status of its own.
///
/// Gnani's page does not show the event's data, so it is read as an error
/// body in any of the six shapes; the kind is that of the `status_code` it
/// names, and `Upstream` when it names none.
pub(super) fn from_event(data: &[u8], credential: &str) -> ProviderError {
    let read = read(data).unwrap_or(Read {
        code: None,
        message: None,
    });
    let parsed: Value = serde_json::from_slice(data).unwrap_or_default();
    let status = ["/status_code", "/detail/status_code", "/error/status_code"]
        .into_iter()
        .find_map(|place| parsed.pointer(place)?.as_u64())
        .and_then(|status| u16::try_from(status).ok())
        .unwrap_or_default();
    let message = read.message.map_or_else(
        || "the provider reported an error while it spoke".to_owned(),
        |message| redact(&message, credential),
    );
    ProviderError::new(kind_of(status, read.code.as_deref()), message)
}

/// What an error body says: its code and its message, each when it has one.
struct Read {
    code: Option<String>,
    message: Option<String>,
}

/// The code and the message of an error body in any of the six shapes;
/// `None` when the body is not a JSON object.
fn read(body: &[u8]) -> Option<Read> {
    let parsed: Value = serde_json::from_slice(body).ok()?;
    let text = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);
    if let Some(error) = parsed.get("error").filter(|error| error.is_object()) {
        return Some(Read {
            code: text(error.get("type")),
            message: text(error.get("message")),
        });
    }
    if let Some(detail) = parsed.get("detail").filter(|detail| detail.is_object()) {
        return Some(Read {
            code: text(detail.get("error_code")),
            message: text(detail.get("message")),
        });
    }
    if let Some(list) = parsed.get("detail").and_then(Value::as_array) {
        let messages: Vec<&str> = list
            .iter()
            .filter_map(|entry| entry.get("msg").and_then(Value::as_str))
            .collect();
        return Some(Read {
            code: None,
            message: (!messages.is_empty()).then(|| messages.join("; ")),
        });
    }
    let code = text(parsed.get("code")).or_else(|| text(parsed.get("error")));
    Some(Read {
        code,
        message: text(parsed.get("message")),
    })
}

/// The error for a successful answer the adapter cannot use. `message` is
/// fixed text: it never holds any part of the answer.
pub(super) fn invalid_response(status: u16, message: &'static str) -> ProviderError {
    ProviderError::new(ErrorKind::InvalidResponse, message).with_status(status)
}
