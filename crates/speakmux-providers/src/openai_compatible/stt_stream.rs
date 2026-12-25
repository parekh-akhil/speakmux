//! The text of a clip while it is found, as server-sent events.
//!
//! The events are those of
//! <https://developers.openai.com/api/reference/resources/audio/subresources/transcriptions/streaming-events>,
//! read on 2026-12-24: `transcript.text.delta` for each piece of the text,
//! and one `transcript.text.done` with all of it, the languages found and
//! the tokens billed.

use async_trait::async_trait;
use bytes::Bytes;
use reqwest::RequestBuilder;
use serde::Deserialize;
use speakmux_core::speech::{
    Credential, ErrorKind, ProviderError, SttDetail, TranscriptPart, TranscriptSource,
    TranscriptStream,
};

use super::error::invalid_response;
use super::items::Fault;
use super::stt::transcript;
use super::{Answer, OpenAiCompatible};
use crate::{sse, upstream};

impl OpenAiCompatible {
    /// Sends `post`, a clip with `stream` set, and gives its events. A
    /// server that does not know the field and answers with JSON is read as
    /// one that gives the text at once.
    ///
    /// # Errors
    ///
    /// Those of [`open`](Self::open), and of a JSON answer that is no
    /// transcript.
    pub(super) async fn open_transcript(
        &self,
        post: RequestBuilder,
    ) -> Result<TranscriptStream, ProviderError> {
        let response = self.open(post).await?;
        let status = response.status().as_u16();
        if upstream::says_json(response.headers()) {
            let body = response
                .bytes()
                .await
                .map_err(|failure| upstream::from_send(&failure))?;
            return transcript(&whole(status, body), SttDetail::Text).map(TranscriptStream::from);
        }
        Ok(TranscriptStream {
            as_made: true,
            source: Box::new(Source {
                events: sse::Events::new(response),
                status,
                credential: self.context.credential.clone(),
            }),
        })
    }
}

/// `body` as an answer, for [`transcript`].
fn whole(status: u16, body: Bytes) -> Answer {
    Answer {
        status,
        content_type: None,
        body,
    }
}

/// The fields the adapter reads of an event.
#[derive(Deserialize)]
#[serde(tag = "type")]
enum Event {
    #[serde(rename = "transcript.text.delta")]
    Delta { delta: String },
    /// Read once more, as an answer: it has the fields of one.
    #[serde(rename = "transcript.text.done")]
    Done,
    #[serde(rename = "error")]
    Error { error: Fault },
    #[serde(other)]
    Other,
}

struct Source {
    events: sse::Events,
    status: u16,
    /// What no error may repeat.
    credential: Credential,
}

#[async_trait]
impl TranscriptSource for Source {
    async fn next(&mut self) -> Result<TranscriptPart, ProviderError> {
        loop {
            let Some(event) = self.events.next().await? else {
                return Err(ProviderError::new(
                    ErrorKind::Upstream,
                    "the provider ended the transcript before it was complete",
                )
                .with_status(self.status));
            };
            let read = serde_json::from_str(&event.data).map_err(|_| {
                invalid_response(self.status, "an event of the transcript cannot be read")
            })?;
            match read {
                Event::Delta { delta } => return Ok(TranscriptPart::Text(delta)),
                Event::Done => {
                    let done = whole(self.status, Bytes::from(event.data));
                    return transcript(&done, SttDetail::Text).map(TranscriptPart::Complete);
                }
                Event::Error { error } => {
                    return Err(error.into_error(self.credential.expose()));
                }
                Event::Other => {}
            }
        }
    }
}
