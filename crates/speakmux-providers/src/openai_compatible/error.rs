//! Turns an answer that is not a success into a [`ProviderError`]. A failed
//! send, the wait of `retry-after` and redaction are shared with every HTTP
//! adapter in [`upstream`](crate::upstream).

use reqwest::header::HeaderMap;
use serde::Deserialize;
use speakmux_core::speech::{ErrorKind, ProviderError};

pub(super) use crate::upstream::redact;
use crate::upstream::{PROXY_AUTHENTICATION_REQUIRED, PROXY_REFUSED_USER, retry_after};

/// The error body of the OpenAI format: `{"error": {"message": "..."}}`.
#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    message: String,
}

/// The error for an answer whose status is not a success.
///
/// The message is the `error.message` field of a body in the OpenAI error
/// shape, with `credential` replaced wherever the provider repeated it, and
/// `HTTP <status>` for any other body. Whatever the status, the error carries
/// the wait of a `retry-after` header that gives whole seconds: a provider
/// sends one with a 503 as well as with a 429. A 407 is a proxy's, not the
/// provider's.
pub(super) fn from_status(
    status: u16,
    headers: &HeaderMap,
    body: &[u8],
    credential: &str,
) -> ProviderError {
    if status == PROXY_AUTHENTICATION_REQUIRED {
        return ProviderError::new(ErrorKind::Transport, PROXY_REFUSED_USER).with_status(status);
    }
    let kind = match status {
        401 | 403 => ErrorKind::Auth,
        402 | 429 => ErrorKind::Quota,
        413 => ErrorKind::InputTooLarge,
        400 | 404 | 422 => ErrorKind::InvalidRequest,
        _ => ErrorKind::Upstream,
    };
    let message = match serde_json::from_slice::<ErrorBody>(body) {
        Ok(parsed) => redact(&parsed.error.message, credential),
        Err(_) => format!("HTTP {status}"),
    };
    let error = ProviderError::new(kind, message).with_status(status);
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
