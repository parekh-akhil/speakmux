//! The speech requests a conversation is made of, for the log: a clip or a
//! live transcription of the person, and each piece the agent speaks. Each
//! has a line and a row of its own, as if an app had sent it, because each
//! has its own model, its own fallback and its own price.

use axum::http::StatusCode;
use speakmux_core::config::ChainKind;
use speakmux_core::routing::stream::StreamedSpeech;
use speakmux_core::routing::trace::{Attempt, ChainError};
use speakmux_store::usage::{CLIENT_CLOSED, STREAM_BROKEN};

use crate::app::AppState;
use crate::error::Code;
use crate::log::{Arrival, Line, Routing};
use crate::routed::Route;
use crate::streamed;
use crate::usage::Facts;

/// Makes the parts of one conversation.
#[derive(Clone)]
pub(super) struct Parts {
    pub(super) state: AppState,
    pub(super) arrival: Arrival,
}

/// One speech request that has begun. Its line and its row are written when
/// it is dropped, whatever ended it.
pub(super) struct Part {
    state: AppState,
    arrival: Arrival,
    /// It never was a request of its own: nothing is written.
    forgotten: bool,
    pub(super) line: Line,
}

impl Parts {
    /// A request on the side `side` that goes by `route` and begins now. Until
    /// it is told otherwise its client left before it was over.
    pub(super) fn begin(&self, route: &Route<'_>, side: ChainKind) -> Part {
        let language = route.language().and_then(|language| language.shown());
        let facts = Facts {
            side,
            live: false,
            audio_seconds: None,
            characters: None,
            language: language.map(str::to_owned),
            tokens: None,
            prompted: false,
            provider_requests: Vec::new(),
        };
        Part {
            state: self.state.clone(),
            arrival: self.arrival.part(),
            forgotten: false,
            line: Line {
                status: StatusCode::OK,
                code: None,
                routing: Some(route.untried()),
                facts: Some(facts),
                streamed: None,
                live: false,
                first_ms: None,
                cut_short: Some(CLIENT_CLOSED),
                earlier: Vec::new(),
                passed: None,
            },
        }
    }
}

impl Part {
    fn routing(&mut self) -> Option<&mut Routing> {
        self.line.routing.as_mut()
    }

    pub(super) fn facts(&mut self) -> Option<&mut Facts> {
        self.line.facts.as_mut()
    }

    /// It was tried with `attempts`.
    pub(super) fn tried(&mut self, attempts: &[Attempt]) {
        if let Some(routing) = self.routing() {
            routing.attempts = attempts.to_vec();
        }
    }

    /// No target answered it.
    pub(super) fn failed(&mut self, error: &ChainError) {
        let code = Code::of_chain(error);
        self.tried(error.attempts());
        self.line.cut_short = None;
        self.line.status = code.status();
        self.line.code = Some(code);
    }

    /// It was never made: nothing is written of it.
    pub(super) fn forget(mut self) {
        self.forgotten = true;
    }

    /// It is complete.
    pub(super) fn done(&mut self) {
        self.line.cut_short = None;
    }

    /// Its provider failed midway.
    pub(super) fn broke(&mut self) {
        self.line.cut_short = Some(STREAM_BROKEN);
    }

    /// The first sound of `speech` is here.
    pub(super) fn sounds(&mut self, speech: &StreamedSpeech, attempts: &[Attempt]) {
        self.tried(attempts);
        self.line.first_ms = Some(self.arrival.lasted());
        self.line.streamed = Some(streamed::how(speech));
    }

    /// What is known of `speech` so far, after the `first` attempts.
    pub(super) fn heard(&mut self, speech: &StreamedSpeech, first: &[Attempt]) {
        if let Some(facts) = self.facts() {
            facts.audio_seconds = speech.seconds();
            facts.tokens = speech.tokens();
            facts.provider_requests = speech.provider_requests().to_vec();
        }
        if let Some(routing) = self.routing()
            && routing.attempts.len() != first.len() + speech.later_attempts().len()
        {
            routing.attempts = [first, speech.later_attempts()].concat();
        }
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.forgotten {
            self.arrival.ended(&self.state, &self.line);
        }
    }
}
