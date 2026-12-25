//! What every adapter that calls a provider over HTTP needs, whatever the
//! provider's wire format: the header that carries the credential, the error
//! for a request that got no answer, the wait of a `retry-after` header, and
//! a provider's message with the credential taken out.
//!
//! None of these repeats a URL, a query, a request body or reqwest's own
//! text, so what they return can reach a client.

use std::time::Duration;

use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderValue, RETRY_AFTER};
use speakmux_core::speech::{ErrorKind, ProviderError, Refusal};

#[cfg(test)]
#[path = "upstream_tests.rs"]
mod tests;

/// What replaces a credential that a provider repeated in its error message.
const REDACTED: &str = "[redacted]";

/// The value of the header that carries `credential`: `prefix` followed by
/// the credential, marked as sensitive so that it is left out of debug
/// output.
///
/// `prefix` is the scheme and its space, such as `"Bearer "` or `"Token "`,
/// or empty for a header that holds the key alone.
///
/// # Errors
///
/// Returns an [`ErrorKind::Auth`] refusal when the credential is empty, which
/// it also is when it was made of whitespace only, and when the value holds
/// anything but visible ASCII characters, spaces and tabs, for example a line
/// end in the middle of the credential. Such a value cannot be sent, and no
/// server would accept it as a key, so the failure is reported as a rejected
/// credential and not as a transport failure that a retry might cure. Both
/// messages are fixed text.
pub(crate) fn header_value(prefix: &str, credential: &str) -> Result<HeaderValue, ProviderError> {
    if credential.is_empty() {
        return Err(ProviderError::refused(
            ErrorKind::Auth,
            Refusal::Other("no credential is set for this provider, so nothing was sent"),
        ));
    }
    let mut value = HeaderValue::from_str(&format!("{prefix}{credential}")).map_err(|_| {
        ProviderError::refused(
            ErrorKind::Auth,
            Refusal::Other(
                "the credential cannot be sent: it holds a character that is not allowed in a \
                 header",
            ),
        )
    })?;
    value.set_sensitive(true);
    Ok(value)
}

/// The error for a request that got no answer, or whose answer could not be
/// read to its end.
///
/// A timeout is [`ErrorKind::Timeout`]; everything else is
/// [`ErrorKind::Transport`]. The message is chosen from what kind of failure
/// reqwest reports and never repeats reqwest's own text, which holds the
/// request URL and its query.
pub(crate) fn from_send(error: &reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        return ProviderError::new(ErrorKind::Timeout, "the request to the provider timed out");
    }
    let message = if let Some(message) = proxy_failure(error) {
        message
    } else if error.is_connect() {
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

/// The message for a request that a proxy did not carry, or `None` when it
/// did not fail there.
///
/// reqwest has no type of its own for it: the errors of `hyper-util`, which
/// makes the connection, are known by the words they print. A test holds
/// this to those words with a proxy that refuses.
fn proxy_failure(error: &reqwest::Error) -> Option<&'static str> {
    let first = std::error::Error::source(error);
    std::iter::successors(first, |error| error.source()).find_map(|error| {
        let words = error.to_string();
        if words.starts_with("tunnel error: ") {
            Some(if words.ends_with("proxy authorization required") {
                PROXY_REFUSED_USER
            } else if words.ends_with("failed to create underlying connection") {
                "could not connect to the proxy"
            } else {
                "the proxy could not connect to the provider"
            })
        } else if words == "error connecting to socks proxy" {
            Some("could not connect to the provider through the proxy")
        } else {
            None
        }
    })
}

/// The message for a proxy that wants another user name or password.
pub(crate) const PROXY_REFUSED_USER: &str = "the proxy refused the user name or password";

/// The status a proxy answers with when it wants another user name or
/// password. For a provider at an `http://` address it comes as the answer
/// itself.
pub(crate) const PROXY_AUTHENTICATION_REQUIRED: u16 = 407;

/// `message` with every occurrence of `credential` replaced by `[redacted]`.
/// An empty credential replaces nothing.
pub(crate) fn redact(message: &str, credential: &str) -> String {
    if credential.is_empty() {
        return message.to_owned();
    }
    message.replace(credential, REDACTED)
}

/// Whether `headers` say that the body is JSON: `application/json`, or a
/// type whose name ends with `+json`.
pub(crate) fn says_json(headers: &HeaderMap) -> bool {
    let media_type = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    media_type == "application/json" || media_type.ends_with("+json")
}

/// The `retry-after` header as a wait, when it is a whole number of seconds.
/// A date, a fraction or anything else gives `None`.
pub(crate) fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let seconds = headers
        .get(RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some(Duration::from_secs(seconds))
}
