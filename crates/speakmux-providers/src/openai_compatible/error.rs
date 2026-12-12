//! Turns a failed send, or an answer that is not a success, into a
//! [`ProviderError`].

use std::time::Duration;

use reqwest::header::{HeaderMap, RETRY_AFTER};
use serde::Deserialize;
use speakmux_core::speech::{ErrorKind, ProviderError};

/// What replaces a credential that a provider repeated in its error message.
const REDACTED: &str = "[redacted]";

/// The error body of the OpenAI format: `{"error": {"message": "..."}}`.
#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    message: String,
}

/// The error for a request that got no answer, or whose answer could not be
/// read to its end.
///
/// A timeout is [`ErrorKind::Timeout`]; everything else is
/// [`ErrorKind::Transport`]. The message is chosen from what kind of failure
/// reqwest reports and never repeats reqwest's own text, which holds the
/// request URL.
pub(super) fn from_send(error: &reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        return ProviderError::new(ErrorKind::Timeout, "the request to the provider timed out");
    }
    let message = if error.is_connect() {
        "could not connect to the provider"
    } else if error.is_builder() {
        "the request to the provider could not be built"
    } else if error.is_redirect() {
        "the provider redirected the request too many times"
    } else if error.is_body() || error.is_decode() {
        "the provider's answer could not be read"
    } else {
        "the request to the provider failed"
    };
    ProviderError::new(ErrorKind::Transport, message)
}

/// The error for an answer whose status is not a success.
///
/// The message is the `error.message` field of a body in the OpenAI error
/// shape, with `credential` replaced wherever the provider repeated it, and
/// `HTTP <status>` for any other body. Whatever the status, the error carries
/// the wait of a `retry-after` header that gives whole seconds: a provider
/// sends one with a 503 as well as with a 429.
pub(super) fn from_status(
    status: u16,
    headers: &HeaderMap,
    body: &[u8],
    credential: &str,
) -> ProviderError {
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

/// `message` with every occurrence of `credential` replaced by `[redacted]`.
/// An empty credential replaces nothing.
pub(super) fn redact(message: &str, credential: &str) -> String {
    if credential.is_empty() {
        return message.to_owned();
    }
    message.replace(credential, REDACTED)
}

/// The `retry-after` header as a wait, when it is a whole number of seconds.
/// A date, a fraction or anything else gives `None`.
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let seconds = headers
        .get(RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some(Duration::from_secs(seconds))
}
