//! A request whose answer is sent on while it is made, before it has one.

use axum::http::StatusCode;
use speakmux_store::usage::CLIENT_CLOSED;

use crate::app::AppState;
use crate::log::{Arrival, Line, Routing};
use crate::pass_through::Passed;
use crate::usage::Facts;

/// The status the log keeps for a client that left before it had an answer.
const LEFT: u16 = 499;

/// A request for a streamed answer that has no answer yet. Dropped before it
/// has one, because its client left, it writes the line and the row of the
/// request.
pub(crate) struct Waiting<'s> {
    state: &'s AppState,
    arrival: Arrival,
    line: Option<Line>,
}

impl<'s> Waiting<'s> {
    pub(crate) fn new(
        state: &'s AppState,
        arrival: Arrival,
        routing: Routing,
        facts: Facts,
    ) -> Self {
        Self {
            state,
            arrival,
            line: Some(Line {
                status: StatusCode::from_u16(LEFT).unwrap_or_default(),
                code: None,
                routing: Some(routing),
                facts: Some(facts),
                streamed: None,
                live: false,
                first_ms: None,
                cut_short: Some(CLIENT_CLOSED),
                earlier: Vec::new(),
                passed: None,
            }),
        }
    }

    /// The same for a call to a provider's own API.
    pub(crate) fn passing(state: &'s AppState, arrival: Arrival, passed: Passed) -> Self {
        Self {
            state,
            arrival,
            line: Some(Line {
                status: StatusCode::from_u16(LEFT).unwrap_or_default(),
                code: None,
                routing: None,
                facts: None,
                streamed: None,
                live: false,
                first_ms: None,
                cut_short: Some(CLIENT_CLOSED),
                earlier: Vec::new(),
                passed: Some(passed),
            }),
        }
    }

    /// The request has an answer: the log layer writes its line.
    pub(crate) fn answered(mut self) {
        self.line = None;
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if let Some(line) = self.line.take() {
            self.arrival.ended(self.state, &line);
        }
    }
}
