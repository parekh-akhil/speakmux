//! A language model behind the chat completions API of OpenAI, for the
//! answers of a voice agent. OpenAI, most other services and most programs
//! that run a model on one's own computer offer this API.
//!
//! Only text goes each way: `POST <address>` with the conversation and
//! `stream: true`, answered with server-sent events. The format is that of
//! <https://platform.openai.com/docs/api-reference/chat-streaming>.

use std::fmt;

use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use speakmux_core::speech::{Credential, ErrorKind, ProviderError};
use url::Url;

use crate::sse::Events;
use crate::upstream;

#[cfg(test)]
#[path = "chat_tests.rs"]
mod tests;

/// The data of the event that ends an answer.
const DONE: &str = "[DONE]";

const NO_STREAM: &str = "the language model did not answer with a stream of events";
const NOT_READABLE: &str = "the language model sent an event that cannot be read";
const BROKE_OFF: &str = "the language model's answer broke off";
const FAILED: &str = "the language model reported an error";

/// Who wrote a [`Message`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// The owner of the agent: what the model is told to do.
    System,
    /// The person who speaks with the agent.
    User,
    /// The model.
    Assistant,
}

/// One message of a conversation.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Message {
    /// Who wrote it.
    pub role: Role,
    /// What it says.
    #[serde(rename = "content")]
    pub text: String,
}

impl Message {
    /// A message of `role` that says `text`.
    pub fn new(role: Role, text: impl Into<String>) -> Self {
        Self {
            role,
            text: text.into(),
        }
    }
}

/// Shows who wrote it and how long it is, never what it says.
impl fmt::Debug for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Message")
            .field("role", &self.role)
            .field("length", &self.text.len())
            .finish_non_exhaustive()
    }
}

/// A language model that can be asked for the next message of a
/// conversation.
#[derive(Debug, Clone)]
pub struct ChatModel {
    http: reqwest::Client,
    address: Url,
    model: String,
    key: Option<Credential>,
}

/// The JSON body of a request.
#[derive(Serialize)]
struct Body<'a> {
    model: &'a str,
    messages: &'a [Message],
    stream: bool,
}

/// What is read of one event.
#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    /// Set by servers that fail after the answer has begun.
    error: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct Choice {
    #[serde(default)]
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Default, Deserialize)]
struct Delta {
    content: Option<String>,
}

impl ChatModel {
    /// The model `model` at `address`, which is the whole address of its chat
    /// completions, asked through `http` with `key` when it has one.
    #[must_use]
    pub fn new(
        http: reqwest::Client,
        address: Url,
        model: String,
        key: Option<Credential>,
    ) -> Self {
        Self {
            http,
            address,
            model,
            key,
        }
    }

    /// Asks for the next message after `messages` and returns once the
    /// answer has begun. Dropping the answer ends it at the model too.
    ///
    /// # Errors
    ///
    /// `Auth` when the key is refused or cannot be sent, `Quota` for too many
    /// requests or no money left, `InvalidRequest` when the model is unknown
    /// or the request is refused, `Timeout` and `Transport` when no answer
    /// comes, `Upstream` for any other failure of the model and
    /// `InvalidResponse` when the answer is no stream of events. The messages
    /// are fixed text: nothing the model's server wrote is repeated.
    pub async fn answer(&self, messages: &[Message]) -> Result<Answer, ProviderError> {
        let mut request = self
            .http
            .post(self.address.clone())
            .header(ACCEPT, "text/event-stream")
            .json(&Body {
                model: &self.model,
                messages,
                stream: true,
            });
        if let Some(key) = &self.key {
            request = request.header(
                AUTHORIZATION,
                upstream::header_value("Bearer ", key.expose())?,
            );
        }
        let answer = request
            .send()
            .await
            .map_err(|failure| upstream::from_send(&failure))?;
        let status = answer.status().as_u16();
        if !answer.status().is_success() {
            let (kind, message) = refused(status);
            let mut error = ProviderError::new(kind, message).with_status(status);
            if let Some(wait) = upstream::retry_after(answer.headers()) {
                error = error.with_retry_after(wait);
            }
            return Err(error);
        }
        let streams = answer
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|kind| {
                kind.trim_start()
                    .to_ascii_lowercase()
                    .starts_with("text/event-stream")
            });
        if !streams {
            return Err(ProviderError::new(ErrorKind::InvalidResponse, NO_STREAM));
        }
        Ok(Answer {
            events: Events::new(answer),
            finished: false,
        })
    }
}

/// The error for an answer with `status`.
fn refused(status: u16) -> (ErrorKind, &'static str) {
    match status {
        401 | 403 => (ErrorKind::Auth, "the language model refused the key"),
        402 | 429 => (
            ErrorKind::Quota,
            "the language model takes no more requests for now",
        ),
        408 | 504 => (
            ErrorKind::Timeout,
            "the language model did not answer in time",
        ),
        404 => (
            ErrorKind::InvalidRequest,
            "the language model's server knows no such model or address",
        ),
        400..=499 => (
            ErrorKind::InvalidRequest,
            "the language model refused the request",
        ),
        _ => (ErrorKind::Upstream, "the language model failed"),
    }
}

/// An answer while it is written.
pub struct Answer {
    events: Events,
    finished: bool,
}

impl Answer {
    /// The next piece of the answer's text, never empty, or `None` at its
    /// end.
    ///
    /// # Errors
    ///
    /// `Upstream` when the model fails midway, `InvalidResponse` when an
    /// event cannot be read, and `Transport` or `Timeout` when the answer
    /// breaks off before it says that it is finished.
    pub async fn next(&mut self) -> Result<Option<String>, ProviderError> {
        loop {
            let Some(event) = self.events.next().await? else {
                if self.finished {
                    return Ok(None);
                }
                return Err(ProviderError::new(ErrorKind::Transport, BROKE_OFF));
            };
            if event.data.trim() == DONE {
                return Ok(None);
            }
            let chunk: Chunk = serde_json::from_str(&event.data)
                .map_err(|_| ProviderError::new(ErrorKind::InvalidResponse, NOT_READABLE))?;
            if chunk.error.is_some() {
                return Err(ProviderError::new(ErrorKind::Upstream, FAILED));
            }
            let Some(choice) = chunk.choices.into_iter().next() else {
                continue;
            };
            self.finished |= choice.finish_reason.is_some();
            if let Some(text) = choice.delta.content.filter(|text| !text.is_empty()) {
                return Ok(Some(text));
            }
        }
    }
}

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Answer")
            .field("finished", &self.finished)
            .finish_non_exhaustive()
    }
}
