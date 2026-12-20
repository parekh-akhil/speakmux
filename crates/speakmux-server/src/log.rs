//! The log of the server, written through `tracing` at level `INFO`: one
//! line per request, with the target [`TARGET`], and one line per attempt
//! of a routed request, with the target [`ATTEMPT_TARGET`] (decision record
//! 0006, point 5). The subscriber the binary installs adds the time.
//!
//! A request line holds the method ([`OTHER`] for one that is not GET, POST,
//! PUT, DELETE, PATCH, HEAD or OPTIONS), the path of the route that answered
//! ([`OTHER`] for a path no route has; a client can write anything in
//! either place, a key included), the status of the answer, the
//! time the answer took in milliseconds (`latency_ms`), the `model` the
//! request named and the number of `attempts`. Between these two it holds the
//! `language` of a request whose language is known, and the `chain` that
//! runs it when the language chose another than the one the request named:
//!
//! ```text
//! INFO speakmux::request: request method=POST path=/v1/audio/transcriptions status=429 latency_ms=12 model="listen" attempts=2
//! INFO speakmux::request: request method=POST path=/v1/audio/speech status=200 latency_ms=930 model="speak" language="ar" chain="speak-arabic" attempts=1
//! ```
//!
//! An attempt line follows for each attempt, in order: the target `tried`
//! as `provider/model` (never with a key's number), the `code` of its
//! outcome (`ok` for an answer), its `latency_ms`, and the HTTP status the
//! provider answered a failure with (`provider_status`), when it answered
//! one:
//!
//! ```text
//! INFO speakmux::attempt: attempt tried="groq/whisper-large-v3" code="provider_quota" latency_ms=7 provider_status=429
//! ```
//!
//! When the gateway itself did not send the request to the target, such as
//! for a text over its limit, the line holds the reason as `refusal`, fixed
//! text of the gateway, whatever the settings say:
//!
//! ```text
//! INFO speakmux::attempt: attempt tried="groq/canopylabs/orpheus-v1-english" code="unsupported_capability" latency_ms=0 refusal="the voice is not one this target offers"
//! ```
//!
//! With `[server] log_provider_messages = true`, the attempt line of a
//! failed call also holds `provider_message`, the error's own text, which may
//! name the provider's accounts or hosts; it is never in an answer, and with
//! the switch off it is in no line at all.
//!
//! A model that may not be shown, because it could be a key sent where a
//! model belongs, is written as
//! [`HIDDEN_MODEL`], and so is such a `chain`; `model` is `"-"` for a
//! request that names none or was refused before its model was read. A
//! `language` the client sent that has not the form of a language code is
//! written as [`HIDDEN_LANGUAGE`]. No line holds the query of the URL, a header,
//! a key, the body of a request or of an answer, audio, a prompt, a voice
//! or the text to speak.

use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;
use speakmux_core::routing::trace::Attempt;

use crate::admin::PLAYGROUND;
use crate::app::AppState;
use crate::auth::AppSlot;
use crate::error::Code;
use crate::headers::{HIDDEN_MODEL, shown_model};
use crate::models::ONE_MODEL;
use crate::usage::{self, Ended, Facts};

/// The target of the request lines, by which a subscriber can choose them.
pub const TARGET: &str = "speakmux::request";

/// The target of the attempt lines.
pub const ATTEMPT_TARGET: &str = "speakmux::attempt";

/// What a request line writes for `GET /v1/models/{model}`: the model is
/// its own field of the line.
const ONE_MODEL_LOGGED: &str = "/v1/models/{model}";

/// What a request line writes for a method it does not name, and for a path
/// no route of the server has.
pub const OTHER: &str = "(other)";

/// What a request line writes for a language the client sent that may not
/// be shown.
pub const HIDDEN_LANGUAGE: &str = "(language not shown)";

/// What a request was routed to, kept with its answer for the log.
#[derive(Clone)]
pub(crate) struct Routing {
    /// The model the request named.
    pub(crate) model: String,
    /// The language of the request, as a line may show it.
    pub(crate) language: Option<String>,
    /// The chain that runs the request, when it is not the one named.
    pub(crate) chain: Option<String>,
    /// The attempts made for the request.
    pub(crate) attempts: Vec<Attempt>,
}

impl Routing {
    /// That of a request that named `model` and was given to no chain.
    pub(crate) fn of(model: &str) -> Self {
        Self {
            model: model.to_owned(),
            language: None,
            chain: None,
            attempts: Vec::new(),
        }
    }
}

/// Keeps `routing` with `response`, for the log.
pub(crate) fn keep(response: &mut Response, routing: Routing) {
    response.extensions_mut().insert(routing);
}

/// Runs `request` and writes its line and those of its attempts once the
/// answer is ready. With `log_provider_messages` of the server on, the
/// attempt lines hold the provider's own error text.
pub(crate) async fn log_request(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let method = shown_method(request.method());
    let route = request.extensions().get::<MatchedPath>().cloned();
    let path = match route.as_ref().map_or(OTHER, MatchedPath::as_str) {
        ONE_MODEL => ONE_MODEL_LOGGED,
        path => path,
    };
    let playground = path.starts_with(PLAYGROUND);
    let slot = AppSlot::default();
    let mut request = request;
    request.extensions_mut().insert(slot.clone());
    let began = Instant::now();
    let mut response = next.run(request).await;
    let latency_ms = millis(began.elapsed());
    let routing = response.extensions_mut().remove::<Routing>();
    let facts = response.extensions_mut().remove::<Facts>();
    let code = response.extensions().get::<Code>().copied();
    if let (Some(facts), Some(routing), Some(log)) = (&facts, &routing, state.usage()) {
        let ended = Ended {
            model: &routing.model,
            attempts: &routing.attempts,
            status: response.status(),
            code,
            latency_ms,
            playground,
            app: slot.take(),
        };
        let entry = usage::entry(&state, facts, &ended);
        if playground {
            usage::cost_headers(&mut response, &entry);
        }
        log.send(entry);
    }
    let routing = routing.as_ref();
    let shown = |name| {
        if state.shows(name) {
            name
        } else {
            HIDDEN_MODEL
        }
    };
    let attempts = routing.map_or([].as_slice(), |routing| routing.attempts.as_slice());
    tracing::info!(
        target: TARGET,
        method = %method,
        path = %path,
        status = response.status().as_u16(),
        latency_ms,
        model = routing.map_or("-", |routing| shown(&routing.model)),
        language = routing.and_then(|routing| routing.language.as_deref()),
        chain = routing.and_then(|routing| routing.chain.as_deref()).map(shown),
        attempts = attempts.len(),
        "request"
    );
    for attempt in attempts {
        attempt_line(attempt, state.server().log_provider_messages);
    }
    response
}

/// The name of `method` when it is one a request line names, and [`OTHER`]
/// otherwise.
fn shown_method(method: &Method) -> &'static str {
    match method.as_str() {
        "GET" => "GET",
        "POST" => "POST",
        "PUT" => "PUT",
        "DELETE" => "DELETE",
        "PATCH" => "PATCH",
        "HEAD" => "HEAD",
        "OPTIONS" => "OPTIONS",
        _ => OTHER,
    }
}

/// Writes the line of one attempt, with the gateway's reason when it
/// refused the target, and with the provider's own error text when
/// `provider_messages` is on.
fn attempt_line(attempt: &Attempt, provider_messages: bool) {
    let tried = format!(
        "{}/{}",
        attempt.target.provider,
        shown_model(&attempt.target.model)
    );
    let provider_message = if provider_messages {
        attempt.provider_message()
    } else {
        None
    };
    tracing::info!(
        target: ATTEMPT_TARGET,
        tried,
        code = attempt.outcome.err().unwrap_or("ok"),
        latency_ms = millis(attempt.latency),
        provider_status = attempt.status(),
        refusal = attempt.refusal(),
        provider_message,
        "attempt"
    );
}

/// `time` in whole milliseconds.
fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}
