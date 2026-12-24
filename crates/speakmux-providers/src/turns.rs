//! The phrases of a live session with a provider that gives whole
//! utterances and does not say which of them answers the end of a phrase:
//! Gnani and Gemini.
//!
//! An utterance is what the provider takes for one, by its silences. It is a
//! phrase, or a part of one when only the client ends phrases. A phrase the
//! client ended is over with the first utterance after which no other is
//! still to come, or once the provider has been quiet for a while: it says
//! nothing when it had nothing left to say.

use std::collections::VecDeque;
use std::time::Duration;

use speakmux_core::speech::{LiveEvent, Phrase};
use tokio::time::Instant;

/// How long the provider may say nothing after the end of a phrase before
/// the phrase is taken as complete.
const QUIET: Duration = Duration::from_millis(1_500);

/// The same while it has said that someone speaks, so that words must come,
/// unless the provider is given longer.
const EXPECTED: Duration = Duration::from_secs(4);

/// The languages written without spaces between words, by the first part of
/// their codes.
const UNSPACED: [&str; 8] = ["cmn", "ja", "km", "lo", "my", "th", "yue", "zh"];

/// What parts two stretches of speech in `language`: a space, or nothing in
/// a language that is written without.
pub(crate) fn space(language: Option<&str>) -> &'static str {
    let first = language.and_then(|language| language.split('-').next());
    match first {
        Some(code) if UNSPACED.iter().any(|one| one.eq_ignore_ascii_case(code)) => "",
        _ => " ",
    }
}

/// What ends once its words are complete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// A phrase the client ended.
    Phrase,
    /// The session. `unended`: audio came after the last phrase was ended.
    Session { unended: bool },
}

/// The phrases of one session.
#[derive(Debug)]
pub(crate) struct Turns {
    /// Whether only the client ends phrases.
    committed: bool,
    /// How long words that must come may take.
    expected: Duration,
    /// The language the session was asked for.
    language: Option<String>,
    /// The language the provider heard in this phrase.
    heard: Option<String>,
    /// The settled words of the phrase so far.
    text: String,
    /// The utterances whose words are still to come.
    open: usize,
    ends: VecDeque<End>,
    /// When the last message came, or the last phrase was ended.
    last: Instant,
    over: bool,
    events: VecDeque<LiveEvent>,
}

impl Turns {
    /// The phrases of a session in `language`; `committed` when only the
    /// client ends them.
    pub(crate) fn new(language: Option<String>, committed: bool) -> Self {
        Self {
            committed,
            expected: EXPECTED,
            language,
            heard: None,
            text: String::new(),
            open: 0,
            ends: VecDeque::new(),
            last: Instant::now(),
            over: false,
            events: VecDeque::new(),
        }
    }

    /// The same with `expected` for words that must come.
    pub(crate) fn expecting(mut self, expected: Duration) -> Self {
        self.expected = expected;
        self
    }

    /// A message came.
    pub(crate) fn touch(&mut self) {
        self.last = Instant::now();
    }

    pub(crate) fn say(&mut self, event: LiveEvent) {
        self.events.push_back(event);
    }

    /// An utterance has begun.
    pub(crate) fn begun(&mut self) {
        self.open += 1;
    }

    /// Whether an utterance has begun whose words are still to come.
    pub(crate) fn is_open(&self) -> bool {
        self.open > 0
    }

    /// Words of the utterance that may still change.
    pub(crate) fn partial(&mut self, text: &str) {
        let text = format!("{}{}", self.text, self.spaced(text));
        self.say(LiveEvent::Partial { text });
    }

    /// Words that will not change.
    pub(crate) fn settled(&mut self, text: &str, language: Option<String>) {
        if language.is_some() {
            self.heard = language;
        }
        let text = self.spaced(text);
        if !text.trim().is_empty() {
            self.text.push_str(&text);
            self.say(LiveEvent::Settled { text });
        }
    }

    /// `text` with the space that parts it from the words before it, unless
    /// either has one.
    fn spaced(&self, text: &str) -> String {
        let text = if self.text.is_empty() {
            text.trim_start()
        } else {
            text
        };
        let parted = self.text.is_empty()
            || self.text.ends_with(char::is_whitespace)
            || text.starts_with(char::is_whitespace);
        let language = self.heard.as_deref().or(self.language.as_deref());
        format!("{}{text}", if parted { "" } else { space(language) })
    }

    /// The words of an utterance are complete.
    pub(crate) fn uttered(&mut self) {
        self.open = self.open.saturating_sub(1);
        // With several phrases ended, this utterance is the answer to the
        // first of them, whatever has begun since.
        if self.ends.len() > 1 || (self.open == 0 && !self.ends.is_empty()) {
            self.answer();
        } else if !self.committed && !self.text.is_empty() {
            self.phrase(false);
        }
    }

    /// The client ended a phrase.
    pub(crate) fn end(&mut self) {
        self.ends.push_back(End::Phrase);
        self.touch();
    }

    /// No more audio comes. `unended`: some came since the last phrase was
    /// ended.
    pub(crate) fn finishing(&mut self, unended: bool) {
        self.touch();
        self.ends.push_back(End::Session { unended });
        self.end_at_once();
    }

    /// When the first end is over without an answer.
    pub(crate) fn quiet_at(&self) -> Option<Instant> {
        let wait = if self.open == 0 { QUIET } else { self.expected };
        (!self.ends.is_empty()).then(|| self.last + wait)
    }

    /// Nothing came until [`quiet_at`](Self::quiet_at).
    pub(crate) fn quiet(&mut self) {
        self.open = 0;
        self.answer();
        self.touch();
    }

    /// The session is over: every end is.
    pub(crate) fn finish(&mut self) {
        while !self.ends.is_empty() {
            self.answer();
        }
        if !self.text.is_empty() {
            self.phrase(false);
        }
        self.over = true;
    }

    /// What is to be said next.
    pub(crate) fn next(&mut self) -> Option<LiveEvent> {
        self.events.pop_front()
    }

    /// Whether the session was ended and all its words were said.
    pub(crate) fn is_over(&self) -> bool {
        self.over
    }

    /// The words of the first end are complete.
    fn answer(&mut self) {
        match self.ends.pop_front() {
            Some(End::Phrase) => self.phrase(true),
            Some(End::Session { .. }) => {
                if !self.text.is_empty() {
                    self.phrase(false);
                }
                self.over = true;
            }
            None => {}
        }
        self.end_at_once();
    }

    /// Ends the session when nothing more can come: without audio after the
    /// last phrase, and with every utterance complete.
    fn end_at_once(&mut self) {
        if self.open == 0 && self.ends.front() == Some(&End::Session { unended: false }) {
            self.answer();
        }
    }

    fn phrase(&mut self, committed: bool) {
        let heard = self.heard.take();
        self.events.push_back(LiveEvent::Phrase(Phrase {
            text: std::mem::take(&mut self.text),
            words: Vec::new(),
            language: heard.or_else(|| self.language.clone()),
            committed,
        }));
    }
}

#[cfg(test)]
#[path = "turns_tests.rs"]
mod tests;
