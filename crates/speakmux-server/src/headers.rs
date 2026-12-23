//! The headers that say how a request was routed. Every answer of the
//! server carries the first, success or error; an answer that comes from a
//! provider carries the last three; those between are there when they
//! apply:
//!
//! - `X-Speakmux-Attempts`: every target tried, in order, each as
//!   `provider/model` and the code of its outcome (`ok` for an answer), with
//!   `, ` between two. A run of attempts with the same target and outcome
//!   is written once, followed by ` x` and their count:
//!   `a/m provider_quota x3, groq/whisper-large-v3 ok`. The value is empty
//!   when no target was tried: for every answer not routed through a chain,
//!   such as an error found in the request before routing, `/health` or an
//!   unknown path. It holds at most [`MAX_ATTEMPTS_LENGTH`]
//!   bytes, all included: when the whole list is longer, the entries that
//!   do not fit beside the count are left out, and the value ends with
//!   `, +N more`, where `N` is the number of attempts left out.
//! - `X-Speakmux-Language`, on every answer, success or error, of a request
//!   whose chain was chosen and whose language is known: the `language` the
//!   client sent, as written, or the code of the configuration for a
//!   language found from the text or the `default_language` of the chain. A
//!   `language` that has not the form of a language code may be a secret sent
//!   in the wrong field, and the header is then left out
//!   ([`Language::shown`](speakmux_core::routing::language::Language::shown)).
//! - `X-Speakmux-Ignored`, on speech only: the fields of the request the
//!   target that answered could not use and was not sent, with `, ` between
//!   two: `instructions`, then `language`, which is named only when the
//!   client sent it; absent when there are none.
//! - `X-Speakmux-Streamed`, on speech that is sent on while it is made only:
//!   `provider` when the provider sends it while making it, `pieces` when the
//!   provider gives finished audio, for each piece of the text or for all of
//!   it. `X-Speakmux-Latency-Ms` is then the time to the first sound, and
//!   `X-Speakmux-Attempts` holds what was tried until then.
//! - `X-Speakmux-Provider`, `X-Speakmux-Model` and `X-Speakmux-Latency-Ms`,
//!   only when a provider answered: the provider entry and the model of the
//!   target that answered, and how long it took, in whole milliseconds: the
//!   time of its call that answered or, for text it spoke in pieces, the
//!   times of its pieces added up.
//!
//! A key's number (`#2`) is never in a header: a target is named by its
//! provider entry and model only. A model is written only when it is an
//! ordinary name that may be shown
//! ([`is_shown_model`]); any other is
//! written as [`HIDDEN_MODEL`], since it may be a key written where a model
//! belongs.

use axum::http::{HeaderMap, HeaderName, HeaderValue};
use axum::response::Response;
use speakmux_core::config::is_shown_model;
use speakmux_core::routing::target::TargetId;
use speakmux_core::routing::trace::{Attempt, Routed};
use speakmux_core::speech::TtsField;

/// The attempts of the request.
pub const ATTEMPTS: HeaderName = HeaderName::from_static("x-speakmux-attempts");
/// The provider entry of the target that answered.
pub const PROVIDER: HeaderName = HeaderName::from_static("x-speakmux-provider");
/// The model of the target that answered.
pub const MODEL: HeaderName = HeaderName::from_static("x-speakmux-model");
/// How long the answering call took, in milliseconds.
pub const LATENCY_MS: HeaderName = HeaderName::from_static("x-speakmux-latency-ms");

/// The language of the request.
pub const LANGUAGE: HeaderName = HeaderName::from_static("x-speakmux-language");

/// The fields of a speech request the answering target did not use.
pub const IGNORED: HeaderName = HeaderName::from_static("x-speakmux-ignored");

/// How the audio of an answer that is sent on while it is made comes.
pub const STREAMED: HeaderName = HeaderName::from_static("x-speakmux-streamed");

/// The longest `X-Speakmux-Attempts` value, in bytes, the count of the
/// attempts left out included.
pub const MAX_ATTEMPTS_LENGTH: usize = 1024;

/// What a header writes for a model that may not be shown.
pub const HIDDEN_MODEL: &str = "(model not shown)";

/// `response` with the headers of a request a target answered: its
/// attempts, and the target that answered with the time it took.
pub(crate) fn answered<T>(response: Response, routed: &Routed<T>) -> Response {
    let mut response = tried(response, &routed.attempts);
    let headers = response.headers_mut();
    let TargetId {
        provider, model, ..
    } = &routed.target;
    insert(headers, PROVIDER, provider);
    insert(headers, MODEL, shown_model(model));
    insert(headers, LATENCY_MS, &routed.latency.as_millis().to_string());
    response
}

/// `response` with the headers of a request no target answered, whose
/// calls and refusals are `attempts`.
pub(crate) fn tried(mut response: Response, attempts: &[Attempt]) -> Response {
    insert(response.headers_mut(), ATTEMPTS, &attempts_value(attempts));
    response
}

/// `response` with `X-Speakmux-Language` naming the language of the
/// request, `shown` when it is known and may be shown; unchanged without.
pub(crate) fn language(mut response: Response, shown: Option<&str>) -> Response {
    if let Some(code) = shown {
        insert(response.headers_mut(), LANGUAGE, code);
    }
    response
}

/// `response` with `X-Speakmux-Ignored` naming `fields`, the fields of a
/// speech request the answering target did not use, with `, ` between two;
/// unchanged when there are none.
pub(crate) fn ignored(mut response: Response, fields: &[TtsField]) -> Response {
    if !fields.is_empty() {
        let names: Vec<&str> = fields.iter().map(|field| field.name()).collect();
        insert(response.headers_mut(), IGNORED, &names.join(", "));
    }
    response
}

/// `response` with `X-Speakmux-Streamed` saying `how`.
pub(crate) fn streamed(mut response: Response, how: &str) -> Response {
    insert(response.headers_mut(), STREAMED, how);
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

/// The value of `X-Speakmux-Attempts` for `attempts`: every run of
/// [`runs`] while the whole value fits in [`MAX_ATTEMPTS_LENGTH`] bytes;
/// otherwise as many runs as fit with room kept for `, +N more`, then that.
pub(crate) fn attempts_value(attempts: &[Attempt]) -> String {
    let runs = runs(attempts);
    let entries: Vec<String> = runs
        .iter()
        .map(|(entry, count)| {
            if *count > 1 {
                format!("{entry} x{count}")
            } else {
                entry.clone()
            }
        })
        .collect();
    let whole = entries.join(", ");
    if whole.len() <= MAX_ATTEMPTS_LENGTH {
        return whole;
    }
    // The count left out is at most the number of attempts, so its suffix
    // is never longer than this one.
    let room = MAX_ATTEMPTS_LENGTH.saturating_sub(more(true, attempts.len()).len());
    let mut value = String::new();
    let mut shown = 0;
    for (entry, (_, count)) in entries.iter().zip(&runs) {
        let separator = if value.is_empty() { "" } else { ", " };
        if value.len() + separator.len() + entry.len() > room {
            break;
        }
        value.push_str(separator);
        value.push_str(entry);
        shown += count;
    }
    let suffix = more(!value.is_empty(), attempts.len() - shown);
    value.push_str(&suffix);
    value
}

/// `+N more`, after `, ` when it follows an entry.
fn more(after_an_entry: bool, left: usize) -> String {
    let separator = if after_an_entry { ", " } else { "" };
    format!("{separator}+{left} more")
}

/// The attempts as `provider/model outcome`, with each run of equal ones
/// counted once. A model that may not be shown is [`HIDDEN_MODEL`].
fn runs(attempts: &[Attempt]) -> Vec<(String, usize)> {
    let mut runs: Vec<(String, usize)> = Vec::new();
    for attempt in attempts {
        let TargetId {
            provider, model, ..
        } = &attempt.target;
        let outcome = attempt.outcome.err().unwrap_or("ok");
        let entry = format!("{provider}/{} {outcome}", shown_model(model));
        match runs.last_mut() {
            Some((last, count)) if *last == entry => *count += 1,
            _ => runs.push((entry, 1)),
        }
    }
    runs
}

/// `model` when it may be shown ([`is_shown_model`]), and otherwise
/// [`HIDDEN_MODEL`]: it may be a key written in the wrong place.
pub(crate) fn shown_model(model: &str) -> &str {
    if is_shown_model(model) {
        model
    } else {
        HIDDEN_MODEL
    }
}

#[cfg(test)]
#[path = "headers_tests.rs"]
mod tests;
