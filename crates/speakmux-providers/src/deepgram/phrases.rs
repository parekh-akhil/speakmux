//! Deepgram's answers during a live session, read as phrases.
//!
//! The messages are those of
//! <https://developers.deepgram.com/reference/speech-to-text/listen-streaming>.
//! Deepgram transcribes the audio in stretches. `Results` for a stretch come
//! again and again while it goes on, then once with `is_final`: its words are
//! settled. A phrase is one or more stretches. It ends at a pause, which
//! Deepgram marks with `speech_final` or, when noise hides the pause, with
//! `UtteranceEnd`; or where the client says, with `Finalize`.
//!
//! Deepgram answers a `Finalize` with `Results` that say `from_finalize`, but
//! not always: it says nothing when it had little audio left. So a phrase
//! the client ended is over at the first of these:
//!
//! - `Results` with `from_finalize` that reach the place where it was ended,
//! - `Results` about audio after that place,
//! - [`QUIET`] without a message.

use std::collections::VecDeque;
use std::time::Duration;

use serde::Deserialize;
use speakmux_core::speech::{ErrorKind, LiveEvent, Phrase, ProviderError, Word};
use tokio::time::Instant;

/// How long Deepgram may say nothing after a `Finalize` before the phrase is
/// taken as complete.
const QUIET: Duration = Duration::from_millis(1_500);

/// How far before the end of a phrase its last `Results` may end, in
/// seconds: Deepgram works on frames, and the last may be short.
const SHORT_OF: f64 = 0.25;

/// How far before the end of a phrase the first `Results` after it may
/// begin, in seconds.
const EARLY: f64 = 0.05;

/// The languages written without spaces between words, by their first two
/// letters.
const UNSPACED: [&str; 3] = ["ja", "th", "zh"];

/// The phrases of one session.
#[derive(Debug)]
pub(super) struct Phrases {
    /// The language the session was asked for.
    language: Option<String>,
    /// What parts two stretches of a phrase.
    space: &'static str,
    /// The settled words of the phrase so far.
    text: String,
    words: Vec<Word>,
    /// The language Deepgram gave its words.
    heard: Option<String>,
    /// The places, in seconds of audio, where the client ended phrases that
    /// are not over yet.
    ended: VecDeque<f64>,
    /// When the last message came, or the last phrase was ended.
    last: Instant,
    /// What is to be said.
    events: VecDeque<LiveEvent>,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum Message {
    Results(Results),
    SpeechStarted {
        #[serde(default)]
        timestamp: f64,
    },
    UtteranceEnd,
    Error,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Results {
    #[serde(default)]
    is_final: bool,
    #[serde(default)]
    speech_final: bool,
    #[serde(default)]
    from_finalize: bool,
    #[serde(default)]
    start: f64,
    #[serde(default)]
    duration: f64,
    channel: Channel,
}

#[derive(Deserialize)]
struct Channel {
    alternatives: Vec<Alternative>,
}

#[derive(Deserialize)]
struct Alternative {
    transcript: String,
    #[serde(default)]
    words: Vec<HeardWord>,
    #[serde(default)]
    languages: Vec<String>,
}

#[derive(Deserialize)]
struct HeardWord {
    word: String,
    #[serde(default)]
    punctuated_word: Option<String>,
    start: f64,
    end: f64,
}

impl Phrases {
    pub(super) fn new(language: Option<String>) -> Self {
        let unspaced = language.as_deref().is_some_and(|language| {
            UNSPACED
                .iter()
                .any(|code| language.get(..2).is_some_and(|start| start == *code))
        });
        Self {
            language,
            space: if unspaced { "" } else { " " },
            text: String::new(),
            words: Vec::new(),
            heard: None,
            ended: VecDeque::new(),
            last: Instant::now(),
            events: VecDeque::new(),
        }
    }

    /// What is to be said next.
    pub(super) fn next(&mut self) -> Option<LiveEvent> {
        self.events.pop_front()
    }

    /// The client ended a phrase after `at` seconds of audio.
    pub(super) fn end_at(&mut self, at: f64) {
        self.ended.push_back(at);
        self.last = Instant::now();
    }

    /// When the first phrase the client ended is over without an answer.
    pub(super) fn quiet_at(&self) -> Option<Instant> {
        (!self.ended.is_empty()).then(|| self.last + QUIET)
    }

    /// Nothing came until [`quiet_at`](Self::quiet_at).
    pub(super) fn quiet(&mut self) {
        if self.ended.pop_front().is_some() {
            self.over(true);
        }
    }

    /// Deepgram has said all: what is left is said too.
    pub(super) fn finish(&mut self) {
        while self.ended.pop_front().is_some() {
            self.over(true);
        }
        if !self.text.is_empty() {
            self.over(false);
        }
    }

    /// Reads one message.
    ///
    /// # Errors
    ///
    /// Returns an `InvalidResponse` error for a message that cannot be read
    /// and an `Upstream` error for one that reports an error.
    pub(super) fn read(&mut self, message: &str) -> Result<(), ProviderError> {
        self.last = Instant::now();
        let message = serde_json::from_str(message).map_err(|_| {
            ProviderError::new(
                ErrorKind::InvalidResponse,
                "a message of the live session cannot be read",
            )
        })?;
        match message {
            Message::Results(results) => self.results(results),
            Message::SpeechStarted { timestamp } => {
                self.events
                    .push_back(LiveEvent::SpeechStarted { at: timestamp });
            }
            Message::UtteranceEnd => {
                if self.ended.is_empty() && !self.text.is_empty() {
                    self.over(false);
                }
            }
            Message::Error => {
                return Err(ProviderError::new(
                    ErrorKind::Upstream,
                    "the provider reported an error in the live session",
                ));
            }
            // `Metadata`, and what may be added.
            Message::Other => {}
        }
        Ok(())
    }

    fn results(&mut self, results: Results) {
        let end = results.start + results.duration;
        // The last answer to a `Finalize` is never about later audio.
        let answered = usize::from(results.from_finalize);
        while self.ended.len() > answered
            && self
                .ended
                .front()
                .is_some_and(|at| results.start + EARLY >= *at)
        {
            self.ended.pop_front();
            self.over(true);
        }
        if let Some(best) = results.channel.alternatives.into_iter().next() {
            self.stretch(best, results.is_final);
        }
        if results.from_finalize {
            while self.ended.front().is_some_and(|at| *at <= end + SHORT_OF) {
                self.ended.pop_front();
                self.over(true);
            }
        } else if results.is_final
            && results.speech_final
            && self.ended.is_empty()
            && !self.text.is_empty()
        {
            self.over(false);
        }
    }

    /// The words of a stretch, which will not change when it `is_final`.
    fn stretch(&mut self, best: Alternative, is_final: bool) {
        if best.transcript.is_empty() {
            return;
        }
        let space = if self.text.is_empty() { "" } else { self.space };
        let text = format!("{space}{}", best.transcript);
        if !is_final {
            let text = format!("{}{text}", self.text);
            self.events.push_back(LiveEvent::Partial { text });
            return;
        }
        self.text.push_str(&text);
        self.words.extend(best.words.into_iter().map(|word| Word {
            word: word.punctuated_word.unwrap_or(word.word),
            start: word.start,
            end: word.end,
        }));
        if self.heard.is_none() {
            self.heard = best.languages.into_iter().next();
        }
        self.events.push_back(LiveEvent::Settled { text });
    }

    /// The phrase is over.
    fn over(&mut self, committed: bool) {
        let heard = self.heard.take();
        self.events.push_back(LiveEvent::Phrase(Phrase {
            text: std::mem::take(&mut self.text),
            words: std::mem::take(&mut self.words),
            language: self.language.clone().or(heard),
            committed,
        }));
    }
}

#[cfg(test)]
#[path = "phrases_tests.rs"]
mod tests;
