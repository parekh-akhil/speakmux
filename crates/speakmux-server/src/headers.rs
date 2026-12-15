//! The headers that say how a request was routed. Every answer of the
//! server carries the first, success or error, and an answer that comes
//! from a provider the other three:
//!
//! - `X-Speakmux-Attempts`: every target tried, in order, each as
//!   `provider/model` and the code of its outcome (`ok` for an answer), with
//!   `, ` between two. A run of attempts with the same target and outcome
//!   is written once, followed by ` x` and their count:
//!   `a/m provider_quota x3, groq/whisper-large-v3 ok`. The value is empty
//!   when no target was tried: for every answer not routed through a chain,
//!   such as an error found in the request before routing, `/health` or an
//!   unknown path. It holds at most [`MAX_ATTEMPTS_LENGTH`]
//!   bytes: entries that would go past that are left out, and the value
//!   ends with `, +N more`, where `N` is the number of attempts left out.
//! - `X-Speakmux-Provider`, `X-Speakmux-Model` and `X-Speakmux-Latency-Ms`,
//!   only when a provider answered: the provider entry and the model of the
//!   target that answered, and how long it took, in whole milliseconds: the
//!   time of its call that answered or, for text it spoke in pieces, the
//!   times of its pieces added up.
//!
//! A key's number (`#2`) is never in a header: a target is named by its
//! provider entry and model only, both of which the configuration has
//! checked to hold no control character.

use axum::http::{HeaderMap, HeaderName, HeaderValue};
use axum::response::Response;
use speakmux_core::routing::target::TargetId;
use speakmux_core::routing::trace::{Attempt, Routed};

/// The attempts of the request.
pub const ATTEMPTS: HeaderName = HeaderName::from_static("x-speakmux-attempts");
/// The provider entry of the target that answered.
pub const PROVIDER: HeaderName = HeaderName::from_static("x-speakmux-provider");
/// The model of the target that answered.
pub const MODEL: HeaderName = HeaderName::from_static("x-speakmux-model");
/// How long the answering call took, in milliseconds.
pub const LATENCY_MS: HeaderName = HeaderName::from_static("x-speakmux-latency-ms");

/// The longest `X-Speakmux-Attempts` value, in bytes, before the count of
/// the attempts left out.
pub const MAX_ATTEMPTS_LENGTH: usize = 1024;

/// `response` with the headers of a request a target answered: its
/// attempts, and the target that answered with the time it took.
pub(crate) fn answered<T>(response: Response, routed: &Routed<T>) -> Response {
    let mut response = tried(response, &routed.attempts);
    let headers = response.headers_mut();
    let TargetId {
        provider, model, ..
    } = &routed.target;
    insert(headers, PROVIDER, provider);
    insert(headers, MODEL, model);
    insert(headers, LATENCY_MS, &routed.latency.as_millis().to_string());
    response
}

/// `response` with the headers of a request no target answered, whose
/// calls and refusals are `attempts`.
pub(crate) fn tried(mut response: Response, attempts: &[Attempt]) -> Response {
    insert(response.headers_mut(), ATTEMPTS, &attempts_value(attempts));
    response
}

/// `response` with an empty `X-Speakmux-Attempts` when it has none: the
/// last layer of every answer of the server.
pub(crate) async fn always(mut response: Response) -> Response {
    if !response.headers().contains_key(ATTEMPTS) {
        response
            .headers_mut()
            .insert(ATTEMPTS, HeaderValue::from_static(""));
    }
    response
}

/// Sets `name` to `value`. A value that cannot be a header value is left
/// out; the configuration's checks of names keep that from happening.
fn insert(headers: &mut HeaderMap, name: HeaderName, value: &str) {
    if let Ok(value) = HeaderValue::from_bytes(value.as_bytes()) {
        headers.insert(name, value);
    }
}

/// The value of `X-Speakmux-Attempts` for `attempts`.
pub(crate) fn attempts_value(attempts: &[Attempt]) -> String {
    let runs = runs(attempts);
    let mut value = String::new();
    let mut shown = 0;
    for (entry, count) in &runs {
        let entry = if *count > 1 {
            format!("{entry} x{count}")
        } else {
            entry.clone()
        };
        let separator = if value.is_empty() { "" } else { ", " };
        if value.len() + separator.len() + entry.len() > MAX_ATTEMPTS_LENGTH {
            break;
        }
        value.push_str(separator);
        value.push_str(&entry);
        shown += count;
    }
    let left = attempts.len() - shown;
    if left > 0 {
        let separator = if value.is_empty() { "" } else { ", " };
        value.push_str(&format!("{separator}+{left} more"));
    }
    value
}

/// The attempts as `provider/model outcome`, with each run of equal ones
/// counted once.
fn runs(attempts: &[Attempt]) -> Vec<(String, usize)> {
    let mut runs: Vec<(String, usize)> = Vec::new();
    for attempt in attempts {
        let TargetId {
            provider, model, ..
        } = &attempt.target;
        let outcome = attempt.outcome.err().unwrap_or("ok");
        let entry = format!("{provider}/{model} {outcome}");
        match runs.last_mut() {
            Some((last, count)) if *last == entry => *count += 1,
            _ => runs.push((entry, 1)),
        }
    }
    runs
}

#[cfg(test)]
#[path = "headers_tests.rs"]
mod tests;
