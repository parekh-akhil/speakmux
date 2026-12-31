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
//! The line of an answer that is sent on while it is made is written when it
//! is over. After `latency_ms`, then the time until its end, it holds
//! `streamed` (`provider` or `pieces`), the time to the first sound as
//! `first_ms` and, when the answer was not completed, why as `cut_short`:
//! `stream_broken` when the provider failed part-way, `client_closed` when
//! the client left. A client that left before the first sound has the status
//! 499, which no client sees.
//!
//! ```text
//! INFO speakmux::request: request method=POST path=/v1/audio/speech status=200 latency_ms=4100 streamed="provider" first_ms=380 model="speak" attempts=1
//! ```
//!
//! The line of a live transcription is written when it is over too. Its
//! status is 101, `latency_ms` is how long it was open, and it holds
//! `live=true` and as `first_ms` the time from its first audio to its first
//! words, when there were any. When it ended with an error the line holds
//! the `code`. It is one line however many sessions of providers it took,
//! while the usage log has a row for each target that heard it.
//!
//! ```text
//! INFO speakmux::request: request method=GET path=/v1/realtime status=101 latency_ms=61200 live=true first_ms=410 model="listen" attempts=1
//! ```
//!
//! A conversation with a voice agent has such a line too, with the agent as
//! its `model` and no attempts. Each phrase it heard, each live transcription
//! and each piece it spoke has a line of its own before it, with the same
//! path, and is a row of the usage log.
//!
//! The line of a call to a provider's own API holds the `provider` entry it
//! went to and the `endpoint`, with the parts an app chooses unfilled, or
//! `(other)` for one that is no speech endpoint. When the call had no answer
//! that could be passed on, `failure` says why, in fixed text of the gateway.
//!
//! ```text
//! INFO speakmux::request: request method=POST path=/passthrough/{provider}/{*path} status=200 latency_ms=840 first_ms=790 provider="deepgram" endpoint="/v1/listen" model="-" attempts=0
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
//! A request that read the metrics ([`metrics`](crate::metrics)) has no line,
//! because a monitoring tool reads them every few seconds. One that was
//! refused has its line.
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
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use speakmux_core::routing::trace::Attempt;
use speakmux_store::usage::Entry;

use crate::access::App;
use crate::admin::PLAYGROUND;
use crate::app::AppState;
use crate::auth::AppSlot;
use crate::ending::Ending;
use crate::error::Code;
use crate::headers::{HIDDEN_MODEL, shown_model};
use crate::metrics::METRICS;
use crate::models::ONE_MODEL;
use crate::pass_through::Passed;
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

/// A request that has arrived: what its line says of it, and when it came.
#[derive(Clone)]
pub(crate) struct Arrival {
    method: &'static str,
    path: String,
    playground: bool,
    slot: AppSlot,
    began: Instant,
    /// Whether it is part of another request, which is the one that is counted.
    is_part: bool,
}

/// How a request ended, for its line and its row.
pub(crate) struct Line {
    /// The status of the answer.
    pub(crate) status: StatusCode,
    /// The code of an error answer.
    pub(crate) code: Option<Code>,
    /// What it was routed to.
    pub(crate) routing: Option<Routing>,
    /// What the endpoint of a speech request noted.
    pub(crate) facts: Option<Facts>,
    /// How the answer was sent on while it was made.
    pub(crate) streamed: Option<&'static str>,
    /// Whether it was a live transcription.
    pub(crate) live: bool,
    /// The time until the first sound of such an answer, or the first words
    /// of a live transcription, in milliseconds.
    pub(crate) first_ms: Option<u64>,
    /// The outcome of an answer that was not completed.
    pub(crate) cut_short: Option<&'static str>,
    /// Who heard the start of a live transcription that moved, in order.
    /// Their attempts are the first of `routing`.
    pub(crate) earlier: Vec<Earlier>,
    /// What a call to a provider's own API was.
    pub(crate) passed: Option<Passed>,
}

/// The part of a live transcription that a target heard before another one
/// went on: a row of its own, because each is priced for itself.
pub(crate) struct Earlier {
    /// How many attempts are its.
    pub(crate) attempts: usize,
    pub(crate) facts: Facts,
    /// How long it had the session.
    pub(crate) lasted: Duration,
    /// Whether it broke.
    pub(crate) cut_short: Option<&'static str>,
}

/// Runs `request` and writes its line and those of its attempts once the
/// answer is ready or, when it is sent on while it is made, once it is over.
/// With `log_provider_messages` of the server on, the attempt lines hold the
/// provider's own error text.
///
/// A client that leaves before there is an answer ends the request without
/// a line, except one that asked for a streamed answer: its endpoint has
/// the [`Arrival`] of the request and writes it.
pub(crate) async fn log_request(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let arrival = Arrival::of(&request);
    let mut request = request;
    request.extensions_mut().insert(arrival.slot.clone());
    request.extensions_mut().insert(arrival.clone());
    let mut response = next.run(request).await;
    let extensions = response.extensions_mut();
    let mut line = Line {
        routing: extensions.remove::<Routing>(),
        facts: extensions.remove::<Facts>(),
        code: extensions.get::<Code>().copied(),
        streamed: None,
        live: false,
        first_ms: None,
        cut_short: None,
        earlier: Vec::new(),
        passed: extensions.remove::<Passed>(),
        status: StatusCode::OK,
    };
    let ending = extensions.remove::<Ending>();
    line.status = response.status();
    if let Some(ending) = ending {
        line.first_ms = Some(millis(arrival.began.elapsed()));
        tokio::spawn(async move {
            if let Some(complete) = ending.over().await {
                complete(&mut line);
                arrival.ended(&state, &line);
            }
        });
        return response;
    }
    let entry = arrival.ended(&state, &line);
    if let Some(entry) = entry.filter(|_| arrival.playground) {
        usage::cost_headers(&mut response, &entry);
    }
    response
}

impl Arrival {
    /// `request` as it arrives now.
    fn of(request: &Request) -> Self {
        let route = request.extensions().get::<MatchedPath>();
        let path = match route.map_or(OTHER, MatchedPath::as_str) {
            ONE_MODEL => ONE_MODEL_LOGGED,
            path => path,
        };
        Self {
            method: shown_method(request.method()),
            path: path.to_owned(),
            playground: path.starts_with(PLAYGROUND),
            slot: AppSlot::default(),
            began: Instant::now(),
            is_part: false,
        }
    }

    /// A request that begins now inside this one, which is open for long: a
    /// clip of a conversation or a piece of its speech. Its app is the same.
    pub(crate) fn part(&self) -> Self {
        Self {
            slot: self.slot.copy(),
            began: Instant::now(),
            is_part: true,
            ..self.clone()
        }
    }

    /// How long ago the request came, in milliseconds.
    pub(crate) fn lasted(&self) -> u64 {
        millis(self.began.elapsed())
    }

    /// Writes the lines of the request, which ended now as `line` says, and
    /// gives its row to the usage log, after those of `earlier`. The row is
    /// `None` for a request that has none, and while the log is off.
    pub(crate) fn ended(&self, state: &AppState, line: &Line) -> Option<Entry> {
        if self.path == METRICS && line.status == StatusCode::OK {
            // Read every few seconds: its lines would be most of the log.
            return None;
        }
        let latency_ms = millis(self.began.elapsed());
        let rows = self.rows(state, line, latency_ms);
        if let Some((metrics, _)) = state.metrics() {
            if !self.is_part {
                metrics.response(&self.path, line.status.as_u16());
            }
            let named = line.routing.as_ref().map(|routing| routing.model.as_str());
            let route = named.filter(|model| state.serves(model) && state.shows(model));
            for row in &rows {
                metrics.speech(row, route);
            }
        }
        if let Some(log) = state.usage() {
            for row in &rows {
                log.send(row.clone());
            }
        }
        let entry = rows
            .into_iter()
            .next_back()
            .filter(|_| state.usage().is_some());
        let passed = line.passed.as_ref();
        if let (Some(passed), Some(log)) = (passed, state.usage()) {
            log.send_passed(passed.row(line, self.method, latency_ms, self.slot.take()));
        }
        let routing = line.routing.as_ref();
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
            method = %self.method,
            path = %self.path,
            status = line.status.as_u16(),
            latency_ms,
            streamed = line.streamed,
            live = line.live.then_some(true),
            first_ms = line.first_ms,
            cut_short = line.cut_short,
            code = line.live.then(|| line.code.map(Code::as_str)).flatten(),
            provider = passed.map(|passed| passed.service.as_str()),
            endpoint = passed.map(|passed| passed.endpoint),
            failure = passed.and_then(|passed| passed.failure.as_deref()),
            model = routing.map_or("-", |routing| shown(&routing.model)),
            language = routing.and_then(|routing| routing.language.as_deref()),
            chain = routing.and_then(|routing| routing.chain.as_deref()).map(shown),
            attempts = attempts.len(),
            "request"
        );
        for attempt in attempts {
            attempt_line(attempt, state.server().log_provider_messages);
        }
        entry
    }

    /// The rows of the request for the usage log and the metrics, when one of
    /// them is on and it was for speech: one, and one more for each time a
    /// live transcription moved.
    fn rows(&self, state: &AppState, line: &Line, latency_ms: u64) -> Vec<Entry> {
        let wanted = state.usage().is_some() || state.metrics().is_some();
        let (true, Some(routing), Some(facts)) = (wanted, &line.routing, &line.facts) else {
            return Vec::new();
        };
        let app = self.slot.take();
        let mut attempts = routing.attempts.as_slice();
        let mut left = latency_ms;
        let mut rows = Vec::new();
        for earlier in &line.earlier {
            let (own, rest) = attempts.split_at(earlier.attempts.min(attempts.len()));
            attempts = rest;
            let lasted = millis(earlier.lasted).min(left);
            left -= lasted;
            let ended = Ended {
                attempts: own,
                code: None,
                latency_ms: lasted,
                first_ms: line.first_ms.filter(|_| rows.is_empty()),
                cut_short: earlier.cut_short,
                ..self.ending(line, &routing.model, app.clone())
            };
            rows.push(usage::entry(state, &earlier.facts, &ended));
        }
        let ended = Ended {
            attempts,
            latency_ms: left,
            first_ms: line.first_ms.filter(|_| rows.is_empty()),
            ..self.ending(line, &routing.model, app)
        };
        rows.push(usage::entry(state, facts, &ended));
        rows
    }

    /// What every row of the request says of its end, without its attempts
    /// and times.
    fn ending<'l>(&self, line: &Line, model: &'l str, app: Option<App>) -> Ended<'l> {
        Ended {
            model,
            attempts: &[],
            status: line.status,
            code: line.code,
            latency_ms: 0,
            playground: self.playground,
            app,
            streamed: line.streamed,
            live: line.live,
            first_ms: None,
            cut_short: line.cut_short,
        }
    }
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
pub(crate) fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}
