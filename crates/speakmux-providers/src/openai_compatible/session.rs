//! Live transcription through a transcription session of OpenAI's Realtime
//! API, a WebSocket at `<base URL>/realtime?intent=transcription`.
//!
//! The messages are those of
//! <https://developers.openai.com/api/docs/guides/realtime-transcription>
//! and of the Realtime API's reference, read on 2026-12-24. Both sides send
//! JSON; the audio goes in base64, at 24 kHz only.
//!
//! OpenAI's live model finds no pauses: a phrase is over where the client
//! says. The words of a phrase come early in `delta` events, and once more,
//! whole, in the `completed` event, which its guide calls the final text. The
//! guide does not say that the two are always the same, so the early words
//! are given as ones that may still change.

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use futures_util::StreamExt;
use serde_json::{Value, json};
use speakmux_core::speech::{
    ErrorKind, LiveInput, LiveRequest, LiveSession, ProviderError, Refusal, Turns,
};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use super::OpenAiCompatible;
use super::items::{Heard, Items, read};
use crate::session::{Events, Told};
use crate::socket;

/// The one rate OpenAI takes, in Hz.
const RATE: u32 = 24_000;

/// The most audio in one message, in bytes: one second.
const PIECE: usize = 48_000;

/// The least audio a phrase may have, in bytes: OpenAI refuses to end one
/// with less than 100 milliseconds.
const LEAST: usize = 4_800;

const NO_LIVE: &str = "this provider does not transcribe speech while it is spoken";
const NO_PAUSES: &str = "this provider does not end a phrase at a pause; the client must";

impl OpenAiCompatible {
    /// Opens a live session. The first message, `session.update`, holds the
    /// settings: the `model`, the `prompt`, the language as `languages` or
    /// `language`, and `turn_detection: null`. The session is open once
    /// `session.updated` answers it.
    ///
    /// # Errors
    ///
    /// Returns an `UnsupportedCapability` error, before anything is sent,
    /// when the vendor has no live sessions, or the request relies on
    /// phrases that end at pauses. Otherwise the error of the answer's
    /// status, or of the `error` event that answers the settings.
    pub(super) async fn open_session(
        &self,
        request: LiveRequest,
    ) -> Result<LiveSession, ProviderError> {
        if !self.options.realtime {
            return Err(refused(NO_LIVE));
        }
        if matches!(
            request.turns,
            Turns::Detected {
                optional: false,
                ..
            }
        ) {
            return Err(refused(NO_PAUSES));
        }
        let mut url = self.realtime.clone();
        url.query_pairs_mut().append_pair("intent", "transcription");
        let (get, key) = socket::asking(self.context.http.get(url));
        let answer = self.open(get).await?;
        let (mut sender, mut receiver) = socket::opened(answer, &key).await?;
        let settings = settings(&request, self.options.language_as_list).to_string();
        socket::send(&mut sender, Message::text(settings)).await?;
        self.updated(&mut receiver).await?;
        let (tell, told) = mpsc::unbounded_channel();
        let items = Items::new(request.language, self.context.credential.clone());
        Ok(LiveSession {
            sample_rate: RATE,
            finds_pauses: false,
            lasts: self.options.live_lasts,
            input: Box::new(Input {
                sender,
                tell,
                unended: 0,
            }),
            events: Box::new(Events::new(receiver, told, items)),
        })
    }

    /// Waits until the server has taken the settings.
    async fn updated(&self, receiver: &mut socket::Receiver) -> Result<(), ProviderError> {
        loop {
            let heard = match receiver.next().await {
                Some(Ok(Message::Text(text))) => read(text.as_bytes())?,
                Some(Ok(Message::Binary(bytes))) => read(&bytes)?,
                Some(Ok(Message::Close(_))) => {
                    return Err(ProviderError::new(
                        ErrorKind::Upstream,
                        "the provider closed the live session before it was open",
                    ));
                }
                Some(Ok(_)) => continue,
                None | Some(Err(_)) => return Err(socket::lost()),
            };
            match heard {
                Heard::Updated => return Ok(()),
                Heard::Error { error } => {
                    return Err(error.into_error(self.context.credential.expose()));
                }
                _ => {}
            }
        }
    }
}

fn refused(why: &'static str) -> ProviderError {
    ProviderError::refused(ErrorKind::UnsupportedCapability, Refusal::Other(why))
}

/// The settings of a session.
fn settings(request: &LiveRequest, language_as_list: bool) -> Value {
    let mut transcription = json!({ "model": request.model });
    let given = |text: &Option<String>| text.clone().filter(|text| !text.trim().is_empty());
    if let Some(language) = given(&request.language) {
        if language_as_list {
            transcription["languages"] = json!([language]);
        } else {
            transcription["language"] = json!(language);
        }
    }
    if let Some(prompt) = given(&request.prompt) {
        transcription["prompt"] = json!(prompt);
    }
    json!({
        "type": "session.update",
        "session": {
            "type": "transcription",
            "audio": { "input": {
                "format": { "type": "audio/pcm", "rate": RATE },
                "transcription": transcription,
                "turn_detection": null,
            }},
        },
    })
}

struct Input {
    sender: socket::Sender,
    tell: mpsc::UnboundedSender<Told>,
    /// The audio since the last end of a phrase, in bytes.
    unended: usize,
}

impl Input {
    async fn say(&mut self, message: Value) -> Result<(), ProviderError> {
        socket::send(&mut self.sender, Message::text(message.to_string())).await
    }

    async fn append(&mut self, audio: &[u8]) -> Result<(), ProviderError> {
        self.unended += audio.len();
        self.say(json!({
            "type": "input_audio_buffer.append",
            "audio": STANDARD.encode(audio),
        }))
        .await
    }

    /// Ends the phrase, with silence after it when it is too short to end.
    async fn end(&mut self) -> Result<(), ProviderError> {
        if let Some(short) = LEAST.checked_sub(self.unended)
            && short > 0
        {
            self.append(&vec![0; short]).await?;
        }
        self.unended = 0;
        self.say(json!({ "type": "input_audio_buffer.commit" }))
            .await
    }

    #[allow(clippy::cast_precision_loss)]
    fn unended_seconds(&self) -> f64 {
        // Exact for phrases far longer than any may be.
        self.unended as f64 / 2.0 / f64::from(RATE)
    }
}

#[async_trait]
impl LiveInput for Input {
    async fn audio(&mut self, audio: Bytes) -> Result<(), ProviderError> {
        for piece in audio.chunks(PIECE) {
            self.append(piece).await?;
        }
        Ok(())
    }

    async fn commit(&mut self) -> Result<(), ProviderError> {
        // The other half knows of it before an answer can come. It is gone
        // only when the session is over.
        let _ = self.tell.send(Told::Ended(self.unended_seconds()));
        if self.unended > 0 {
            self.end().await
        } else {
            Ok(())
        }
    }

    async fn finish(&mut self) -> Result<(), ProviderError> {
        let unended = self.unended > 0;
        let _ = self.tell.send(Told::Finishing { unended });
        if unended { self.end().await } else { Ok(()) }
    }
}
