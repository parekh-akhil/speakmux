//! OpenAI's messages during a live session, read as phrases.
//!
//! OpenAI makes an item of each phrase the client ends. The events about its
//! words name it, and those of two items may come in any order, so the
//! phrases are put back in the order they were ended in.

use std::collections::VecDeque;
use std::time::Duration;

use serde::Deserialize;
use speakmux_core::speech::{Credential, ErrorKind, LiveEvent, Phrase, ProviderError};
use tokio::time::Instant;

use crate::session::Reading;
use crate::upstream::redact;

/// How long OpenAI may say nothing while the words of an ended phrase are
/// still to come before the phrase is taken as complete.
const QUIET: Duration = Duration::from_secs(10);

/// What OpenAI says, with only the fields the adapter reads.
#[derive(Deserialize)]
#[serde(tag = "type")]
pub(super) enum Heard {
    #[serde(rename = "session.updated")]
    Updated,
    #[serde(rename = "input_audio_buffer.committed")]
    Committed { item_id: String },
    #[serde(rename = "conversation.item.input_audio_transcription.delta")]
    Delta {
        item_id: String,
        #[serde(default)]
        delta: String,
    },
    #[serde(rename = "conversation.item.input_audio_transcription.completed")]
    Completed {
        item_id: String,
        transcript: String,
        #[serde(default)]
        languages: Vec<Language>,
    },
    #[serde(rename = "conversation.item.input_audio_transcription.failed")]
    Failed { error: Fault },
    #[serde(rename = "error")]
    Error { error: Fault },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
pub(super) struct Language {
    code: String,
}

/// The error of an event.
#[derive(Deserialize)]
pub(super) struct Fault {
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

impl Fault {
    /// The error it stands for, without `credential`.
    pub(super) fn into_error(self, credential: &str) -> ProviderError {
        let code = self.code.as_deref().unwrap_or_default();
        let kind = match (code, self.kind.as_deref().unwrap_or_default()) {
            ("invalid_api_key", _) | (_, "authentication_error" | "permission_error") => {
                ErrorKind::Auth
            }
            ("insufficient_quota" | "rate_limit_exceeded", _)
            | (_, "insufficient_quota" | "rate_limit_error") => ErrorKind::Quota,
            ("session_expired", _) => ErrorKind::Upstream,
            (_, "invalid_request_error") => ErrorKind::InvalidRequest,
            _ => ErrorKind::Upstream,
        };
        let message = self
            .message
            .unwrap_or_else(|| "the provider reported an error in the live session".to_owned());
        ProviderError::new(kind, redact(&message, credential))
    }
}

/// Reads one message.
///
/// # Errors
///
/// Returns an `InvalidResponse` error for one that cannot be read.
pub(super) fn read(message: &[u8]) -> Result<Heard, ProviderError> {
    serde_json::from_slice(message).map_err(|_| {
        ProviderError::new(
            ErrorKind::InvalidResponse,
            "a message of the live session cannot be read",
        )
    })
}

/// A place where a phrase was ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct End {
    /// Whether the client ended it, or the end of the audio did.
    committed: bool,
    /// Whether it had audio, so that OpenAI makes an item of it.
    heard: bool,
}

/// An item and the words it has so far.
#[derive(Debug)]
struct Item {
    id: String,
    early: String,
    /// The final words and their language.
    settled: Option<(String, Option<String>)>,
}

/// The phrases of one session.
pub(super) struct Items {
    /// The language the session was asked for.
    language: Option<String>,
    /// What no error may repeat.
    credential: Credential,
    /// The items whose phrases are not over, in order.
    items: VecDeque<Item>,
    /// The last item whose phrase was taken as complete without its final
    /// words, which may still come.
    given_up: Option<String>,
    /// How many phrases were taken as complete before OpenAI named an item
    /// for them.
    unnamed: usize,
    ends: VecDeque<End>,
    /// When the last message came, or the last phrase was ended.
    last: Instant,
    finishing: bool,
    events: VecDeque<LiveEvent>,
}

impl Items {
    pub(super) fn new(language: Option<String>, credential: Credential) -> Self {
        Self {
            language,
            credential,
            items: VecDeque::new(),
            given_up: None,
            unnamed: 0,
            ends: VecDeque::new(),
            last: Instant::now(),
            finishing: false,
            events: VecDeque::new(),
        }
    }

    /// The item `id`, made when it is new. `None` for one that is over.
    fn item(&mut self, id: String) -> Option<&mut Item> {
        if self.given_up.as_ref() == Some(&id) {
            return None;
        }
        let at = match self.items.iter().position(|item| item.id == id) {
            Some(at) => at,
            None if self.unnamed > 0 => {
                self.unnamed -= 1;
                self.given_up = Some(id);
                return None;
            }
            None => {
                self.items.push_back(Item {
                    id,
                    early: String::new(),
                    settled: None,
                });
                self.items.len() - 1
            }
        };
        self.items.get_mut(at)
    }

    /// Says the early words of the item `id` when its phrase is the first
    /// that is not over; those of a later one wait for their turn.
    fn early(&mut self, id: &str) {
        let first = self.items.front().filter(|item| {
            item.id == id && item.settled.is_none() && !item.early.trim().is_empty()
        });
        if let Some(item) = first {
            let text = item.early.trim_start().to_owned();
            self.events.push_back(LiveEvent::Partial { text });
        }
    }

    /// Says every phrase that is over, up to the first that is not.
    fn settle(&mut self) {
        while let Some(end) = self.ends.front().copied() {
            let item = if end.heard {
                match self.items.front() {
                    Some(item) if item.settled.is_some() => self.items.pop_front(),
                    _ => return,
                }
            } else {
                None
            };
            self.over(end, item);
        }
    }

    /// The first phrase is over, with the words of `item`.
    fn over(&mut self, end: End, item: Option<Item>) {
        self.ends.pop_front();
        let (text, heard) = match item {
            Some(item) => item.settled.unwrap_or((item.early, None)),
            None => (String::new(), None),
        };
        let text = text.trim().to_owned();
        if !text.is_empty() {
            self.events
                .push_back(LiveEvent::Settled { text: text.clone() });
        }
        if end.committed || !text.is_empty() {
            self.events.push_back(LiveEvent::Phrase(Phrase {
                text,
                words: Vec::new(),
                language: self.language.clone().or(heard),
                committed: end.committed,
            }));
        }
        if let Some(id) = self.items.front().map(|item| item.id.clone()) {
            self.early(&id);
        }
    }
}

impl Reading for Items {
    fn read(&mut self, message: &[u8]) -> Result<(), ProviderError> {
        self.last = Instant::now();
        match read(message)? {
            Heard::Committed { item_id } => {
                self.item(item_id);
            }
            Heard::Delta { item_id, delta } => {
                if let Some(item) = self.item(item_id.clone()) {
                    item.early.push_str(&delta);
                }
                self.early(&item_id);
            }
            Heard::Completed {
                item_id,
                transcript,
                languages,
            } => {
                let language = languages.into_iter().next().map(|language| language.code);
                if let Some(item) = self.item(item_id) {
                    item.settled = Some((transcript, language));
                }
                self.settle();
            }
            Heard::Failed { error } | Heard::Error { error } => {
                return Err(error.into_error(self.credential.expose()));
            }
            Heard::Updated | Heard::Other => {}
        }
        Ok(())
    }

    /// `at` is how much audio the phrase has.
    fn end_at(&mut self, at: f64) {
        self.last = Instant::now();
        self.ends.push_back(End {
            committed: true,
            heard: at > 0.0,
        });
        self.settle();
    }

    fn finishing(&mut self, unended: bool) {
        self.last = Instant::now();
        self.finishing = true;
        if unended {
            self.ends.push_back(End {
                committed: false,
                heard: true,
            });
        }
        self.settle();
    }

    fn next(&mut self) -> Option<LiveEvent> {
        self.events.pop_front()
    }

    /// OpenAI leaves the session open after the last words.
    fn is_over(&self) -> bool {
        self.finishing && self.ends.is_empty()
    }

    fn quiet_at(&self) -> Option<Instant> {
        (!self.ends.is_empty()).then(|| self.last + QUIET)
    }

    fn quiet(&mut self) {
        self.last = Instant::now();
        if let Some(end) = self.ends.front().copied() {
            let item = self.items.pop_front();
            match &item {
                Some(item) => self.given_up = Some(item.id.clone()),
                None => self.unnamed += 1,
            }
            self.over(end, item);
        }
        self.settle();
    }

    fn finish(&mut self) {
        while !self.ends.is_empty() {
            self.quiet();
        }
    }
}

#[cfg(test)]
#[path = "items_tests.rs"]
mod tests;
