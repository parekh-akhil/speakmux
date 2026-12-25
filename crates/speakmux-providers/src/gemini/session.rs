//! Live transcription through Google's Live API, a WebSocket.
//!
//! The messages are those of
//! <https://ai.google.dev/gemini-api/docs/live-api/live-transcribe> and
//! <https://ai.google.dev/api/live>, read on 2026-12-24. Both are JSON; the
//! audio goes in base64. Google's guide puts the key in the address; it goes
//! in the header of every other request instead, as Google's own SDK for
//! Python sends it, so that no address holds it.
//!
//! Google gives the words of an utterance again and again while it goes on
//! (`interimInputTranscription`), then once settled (`inputTranscription`).
//! Neither page says whether the settled words can come in parts, nor what
//! ends them. They are complete at the first of these: a mark that the turn
//! is over, words of the next utterance, or [`PARTS`] without more.

use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use speakmux_core::speech::{
    ErrorKind, LiveEvent, LiveInput, LiveRequest, LiveSession, ProviderError, Turns as Ending,
};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;

use super::Gemini;
use crate::session::{Events, Reading, Told};
use crate::turns::Turns;
use crate::upstream::redact;
use crate::{key_terms, socket};

/// The rates Google takes, in Hz.
const RATE: u32 = 16_000;
const TELEPHONE: u32 = 8_000;

/// The longest Google lets a session go on.
const LASTS: Duration = Duration::from_secs(600);

/// The most audio in one message, in bytes: one second at [`RATE`].
const PIECE: usize = 32_000;

/// How long after settled words more of the same utterance may come.
const PARTS: Duration = Duration::from_millis(300);

impl Gemini {
    /// Opens a live session. The first message holds the settings: the
    /// `model`, the `languageCodes` and `customVocabulary` of
    /// `inputAudioTranscription`, as for a clip, and in
    /// `automaticActivityDetection` the silence that ends an utterance, or
    /// that the client ends them. The session is open once Google says
    /// `setupComplete`.
    ///
    /// # Errors
    ///
    /// Those of a transcription of a clip by the status of the answer. When
    /// Google closes the session before it is open, the error of the reason
    /// it gives.
    pub(super) async fn open_session(
        &self,
        request: LiveRequest,
    ) -> Result<LiveSession, ProviderError> {
        let rate = if request.sample_rate == TELEPHONE {
            TELEPHONE
        } else {
            RATE
        };
        let language = request
            .language
            .clone()
            .filter(|language| !language.trim().is_empty());
        let committed = request.turns == Ending::Committed;
        let (get, key) = socket::asking(self.context.http.get(self.live.clone()));
        let answer = self.open(get).await?;
        let (mut sender, mut receiver) = socket::opened(answer, &key).await?;
        let setup = setup(&request, language.as_deref()).to_string();
        socket::send(&mut sender, Message::text(setup)).await?;
        self.set_up(&mut receiver).await?;
        let (tell, told) = mpsc::unbounded_channel();
        let utterances = Utterances {
            turns: Turns::new(language, committed),
            settled_at: None,
        };
        Ok(LiveSession {
            sample_rate: rate,
            finds_pauses: !committed,
            lasts: Some(LASTS),
            input: Box::new(Input {
                sender,
                tell,
                mime_type: format!("audio/pcm;rate={rate}"),
                committed,
                unended: false,
            }),
            events: Box::new(Events::new(receiver, told, utterances).watched()),
        })
    }

    /// Waits until Google says the session is open.
    async fn set_up(&self, receiver: &mut socket::Receiver) -> Result<(), ProviderError> {
        loop {
            let heard = match receiver.next().await {
                Some(Ok(Message::Text(text))) => read(text.as_bytes())?,
                Some(Ok(Message::Binary(bytes))) => read(&bytes)?,
                Some(Ok(Message::Close(frame))) => {
                    return Err(refused(frame, self.context.credential.expose()));
                }
                Some(Ok(_)) => continue,
                None | Some(Err(_)) => return Err(socket::lost()),
            };
            if heard.setup_complete.is_some() {
                return Ok(());
            }
        }
    }
}

/// The settings of a session.
fn setup(request: &LiveRequest, language: Option<&str>) -> Value {
    let mut transcription = json!({});
    if let Some(language) = language {
        transcription["languageCodes"] = json!([language]);
    }
    let prompt = request.prompt.as_deref();
    let terms: Vec<&str> = prompt.into_iter().flat_map(key_terms::of).collect();
    if !terms.is_empty() {
        transcription["customVocabulary"] = json!(terms);
    }
    let detection = match request.turns {
        Ending::Committed => json!({ "disabled": true }),
        Ending::Detected {
            silence_ms: Some(silence),
            ..
        } => json!({ "silenceDurationMs": silence }),
        Ending::Detected { .. } => json!({}),
    };
    json!({ "setup": {
        "model": format!("models/{}", request.model),
        "generationConfig": { "responseModalities": ["TEXT"] },
        "inputAudioTranscription": transcription,
        "realtimeInputConfig": { "automaticActivityDetection": detection },
    }})
}

/// The error of a session Google closed before it was open. Google gives
/// the reason as text and uses the same code for several, so the text says
/// whether it is about the key or a limit.
fn refused(frame: Option<CloseFrame>, credential: &str) -> ProviderError {
    let Some(frame) = frame else {
        return ProviderError::new(
            ErrorKind::Upstream,
            "the provider closed the live session before it was open",
        );
    };
    let reason = frame.reason.as_str();
    let says = |words: &str| reason.to_ascii_lowercase().contains(words);
    let kind = match u16::from(frame.code) {
        _ if says("api key") => ErrorKind::Auth,
        _ if says("quota") || says("resource_exhausted") => ErrorKind::Quota,
        1_007 | 1_008 => ErrorKind::InvalidRequest,
        _ => ErrorKind::Upstream,
    };
    ProviderError::new(kind, redact(reason, credential))
}

/// What Google says, with only the fields the adapter reads.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Heard {
    #[serde(default)]
    setup_complete: Option<Value>,
    #[serde(default)]
    server_content: Option<Content>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Content {
    #[serde(default)]
    interim_input_transcription: Option<Transcription>,
    #[serde(default)]
    input_transcription: Option<Transcription>,
    #[serde(default)]
    generation_complete: bool,
    #[serde(default)]
    turn_complete: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Transcription {
    #[serde(default)]
    text: String,
    #[serde(default)]
    language_code: Option<String>,
}

fn read(message: &[u8]) -> Result<Heard, ProviderError> {
    serde_json::from_slice(message).map_err(|_| {
        ProviderError::new(
            ErrorKind::InvalidResponse,
            "a message of the live session cannot be read",
        )
    })
}

struct Input {
    sender: socket::Sender,
    tell: mpsc::UnboundedSender<Told>,
    mime_type: String,
    /// Whether only the client ends phrases.
    committed: bool,
    /// Whether audio came since the last end of a phrase.
    unended: bool,
}

impl Input {
    async fn say(&mut self, input: Value) -> Result<(), ProviderError> {
        let message = json!({ "realtimeInput": input }).to_string();
        socket::send(&mut self.sender, Message::text(message)).await
    }

    /// Ends the utterance.
    async fn end(&mut self) -> Result<(), ProviderError> {
        self.unended = false;
        if self.committed {
            self.say(json!({ "activityEnd": {} })).await
        } else {
            // More audio opens the stream again.
            self.say(json!({ "audioStreamEnd": true })).await
        }
    }
}

#[async_trait]
impl LiveInput for Input {
    async fn audio(&mut self, audio: Bytes) -> Result<(), ProviderError> {
        if self.committed && !self.unended {
            self.say(json!({ "activityStart": {} })).await?;
        }
        self.unended = true;
        for piece in audio.chunks(PIECE) {
            let audio = json!({ "data": STANDARD.encode(piece), "mimeType": self.mime_type });
            self.say(json!({ "audio": audio })).await?;
        }
        Ok(())
    }

    async fn commit(&mut self) -> Result<(), ProviderError> {
        // The other half knows of it before an answer can come. It is gone
        // only when the session is over.
        let _ = self.tell.send(Told::Ended(0.0));
        if self.unended {
            self.end().await
        } else {
            Ok(())
        }
    }

    async fn finish(&mut self) -> Result<(), ProviderError> {
        let unended = self.unended;
        let _ = self.tell.send(Told::Finishing { unended });
        if unended { self.end().await } else { Ok(()) }
    }
}

/// Google's messages, read as phrases.
struct Utterances {
    turns: Turns,
    /// When the last settled words came of an utterance that may have more.
    settled_at: Option<Instant>,
}

impl Utterances {
    /// The settled words of the utterance are complete, if it has any.
    fn complete(&mut self) {
        if self.settled_at.take().is_some() {
            self.turns.uttered();
        }
    }
}

impl Reading for Utterances {
    fn read(&mut self, message: &[u8]) -> Result<(), ProviderError> {
        self.turns.touch();
        // `goAway`, `usageMetadata` and what may be added are passed over.
        let Some(content) = read(message)?.server_content else {
            return Ok(());
        };
        if let Some(interim) = content.interim_input_transcription
            && !interim.text.trim().is_empty()
        {
            self.complete();
            if !self.turns.is_open() {
                self.turns.begun();
            }
            self.turns.partial(&interim.text);
        }
        if let Some(settled) = content.input_transcription
            && !settled.text.is_empty()
        {
            self.turns.settled(&settled.text, settled.language_code);
            self.settled_at = Some(Instant::now());
        }
        if content.turn_complete || content.generation_complete {
            self.complete();
        }
        Ok(())
    }

    fn end_at(&mut self, _at: f64) {
        self.turns.end();
    }

    fn finishing(&mut self, unended: bool) {
        // Words that just came may be the last.
        self.turns.finishing(unended || self.settled_at.is_some());
    }

    fn next(&mut self) -> Option<LiveEvent> {
        self.turns.next()
    }

    fn is_over(&self) -> bool {
        self.turns.is_over()
    }

    fn quiet_at(&self) -> Option<Instant> {
        match self.settled_at {
            Some(at) => Some(at + PARTS),
            None => self.turns.quiet_at(),
        }
    }

    fn quiet(&mut self) {
        if self.settled_at.is_some() {
            self.complete();
        } else {
            self.turns.quiet();
        }
    }

    fn finish(&mut self) {
        self.complete();
        self.turns.finish();
    }
}
