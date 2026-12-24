//! Reads server-sent events off an answer as they arrive, for every adapter
//! whose provider sends speech that way.
//!
//! The format is that of
//! <https://html.spec.whatwg.org/multipage/server-sent-events.html>: lines of
//! `field: value`, and an empty line after each event. A line ends with a
//! line feed, with or without a carriage return before it. A carriage return
//! alone, which the format also allows, ends no line here: no provider sends
//! one, and one at the end of a network read could not be told from the start
//! of a pair.

use bytes::{Buf, BytesMut};
use speakmux_core::speech::{ErrorKind, ProviderError};

use crate::upstream;

#[cfg(test)]
#[path = "sse_tests.rs"]
mod tests;

/// The most bytes one event may have. The audio of one event is some seconds
/// at most; an answer that goes on without an end of event is no event
/// stream.
const MOST_IN_EVENT: usize = 16 * 1024 * 1024;

/// The byte order mark a stream may start with.
const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";

const TOO_LONG: &str = "the provider sent an event that is too long";
const NOT_TEXT: &str = "the provider sent an event that is not text";

/// One event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Event {
    /// What the `event` field holds; empty when there is none.
    pub(crate) name: String,
    /// The `data` fields, joined by line feeds.
    pub(crate) data: String,
}

/// The events of one answer. Dropping it closes the answer.
pub(crate) struct Events {
    answer: reqwest::Response,
    lines: Lines,
}

impl Events {
    /// The events of `answer`, whose status and headers have been checked.
    pub(crate) fn new(answer: reqwest::Response) -> Self {
        Self {
            answer,
            lines: Lines::default(),
        }
    }

    /// The next event with data, or `None` when the answer has ended. What
    /// arrived of an event whose empty line never came is dropped.
    ///
    /// # Errors
    ///
    /// `Transport` or `Timeout` when the answer breaks off, and
    /// `InvalidResponse`, with fixed text, for an event that is too long or
    /// is not UTF-8.
    pub(crate) async fn next(&mut self) -> Result<Option<Event>, ProviderError> {
        loop {
            let event = self
                .lines
                .event()
                .map_err(|message| ProviderError::new(ErrorKind::InvalidResponse, message))?;
            if event.is_some() {
                return Ok(event);
            }
            let arrived = self
                .answer
                .chunk()
                .await
                .map_err(|failure| upstream::from_send(&failure))?;
            match arrived {
                Some(bytes) => self.lines.held.extend_from_slice(&bytes),
                None => return Ok(None),
            }
        }
    }
}

/// What has arrived of the lines of a stream, and of the event under way.
#[derive(Default)]
struct Lines {
    /// What has arrived and is not read yet.
    held: BytesMut,
    /// How much of `held` is known to have no line feed.
    searched: usize,
    /// Whether the first line has been read.
    begun: bool,
    name: String,
    data: Option<String>,
}

impl Lines {
    /// The next event that has arrived whole.
    fn event(&mut self) -> Result<Option<Event>, &'static str> {
        while let Some(found) = self.held[self.searched..]
            .iter()
            .position(|&byte| byte == b'\n')
        {
            let mut line = self.held.split_to(self.searched + found);
            self.held.advance(1);
            self.searched = 0;
            if !std::mem::replace(&mut self.begun, true) && line.starts_with(BYTE_ORDER_MARK) {
                line.advance(BYTE_ORDER_MARK.len());
            }
            let line = line.strip_suffix(b"\r").unwrap_or(&line);
            if line.is_empty() {
                let name = std::mem::take(&mut self.name);
                if let Some(data) = self.data.take() {
                    return Ok(Some(Event { name, data }));
                }
                continue;
            }
            self.field(std::str::from_utf8(line).map_err(|_| NOT_TEXT)?);
            self.not_too_long()?;
        }
        self.searched = self.held.len();
        self.not_too_long()?;
        Ok(None)
    }

    /// Takes one line of an event. A comment, which starts with a colon, and
    /// a field other than `event` and `data` say nothing.
    fn field(&mut self, line: &str) {
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => value.clone_into(&mut self.name),
            "data" => match &mut self.data {
                Some(data) => {
                    data.push('\n');
                    data.push_str(value);
                }
                None => self.data = Some(value.to_owned()),
            },
            _ => {}
        }
    }

    fn not_too_long(&self) -> Result<(), &'static str> {
        let data = self.data.as_ref().map_or(0, String::len);
        if self.searched + data > MOST_IN_EVENT {
            return Err(TOO_LONG);
        }
        Ok(())
    }
}
