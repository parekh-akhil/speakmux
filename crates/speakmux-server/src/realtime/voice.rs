//! What the gateway says during a session: events, each one JSON object, in
//! the shapes of OpenAI's Realtime API.
//!
//! A task of its own writes them, so that a client that reads slowly does
//! not hold up the audio it sends. At most [`WAITING`] events wait for it.

use std::sync::atomic::{AtomicU64, Ordering};

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures_util::SinkExt;
use futures_util::stream::SplitSink;
use serde_json::{Value, json};
use speakmux_core::routing::target::TargetId;
use speakmux_core::routing::trace::Attempt;
use speakmux_core::speech::{Phrase, Word};
use tokio::sync::mpsc;

use super::items::Ended;
use super::settings::Settings;
use crate::error::ApiError;
use crate::headers::{attempts_value, shown_model};
use crate::usage::LiveRate;

/// The most events that wait for a client that reads slowly.
const WAITING: usize = 256;

/// Where the events of one session go.
pub(super) struct Voice {
    sender: mpsc::Sender<Message>,
    session: String,
    said: AtomicU64,
}

impl Voice {
    /// The voice of the session `session`, and what it says for
    /// [`write`].
    pub(super) fn of(session: &str) -> (Self, mpsc::Receiver<Message>) {
        let (sender, receiver) = mpsc::channel(WAITING);
        let voice = Self {
            sender,
            session: session.to_owned(),
            said: AtomicU64::new(0),
        };
        (voice, receiver)
    }

    /// `event` with an id of its own.
    fn message(&self, mut event: Value) -> Message {
        let number = self.said.fetch_add(1, Ordering::Relaxed);
        event["event_id"] = json!(format!("event_{}_{number}", self.session));
        Message::text(event.to_string())
    }

    /// Says `event`. When the client is gone nobody hears it, which the
    /// reading side finds out.
    pub(super) async fn say(&self, event: Value) {
        let _ = self.sender.send(self.message(event)).await;
    }

    fn session(&self, input: &Value) -> Value {
        json!({
            "id": format!("sess_{}", self.session),
            "object": "realtime.transcription_session",
            "type": "transcription",
            "audio": { "input": input },
        })
    }

    pub(super) async fn created(&self) {
        let input = json!({
            "format": { "type": "audio/pcm", "rate": 24_000 },
            "transcription": null,
            "turn_detection": { "type": "server_vad", "silence_duration_ms": 500 },
        });
        self.say(json!({ "type": "session.created", "session": self.session(&input) }))
            .await;
    }

    /// The session is open, was already open with these `settings`, or goes
    /// on with another target: `opened` says with whom.
    pub(super) async fn updated(&self, settings: &Settings, opened: &Opened) {
        let mut event = json!({
            "type": "session.updated",
            "session": self.session(&settings.shown(opened.finds_pauses)),
            "speakmux": {
                "provider": opened.provider,
                "model": opened.model,
                "attempts": opened.attempts,
                "language": opened.language,
            },
        });
        if let Some(rate) = &opened.rate {
            event["speakmux"]["cost"] =
                json!({ "usd_per_hour": rate.usd_per_hour, "price_as_of": rate.as_of });
        }
        self.say(event).await;
    }

    pub(super) async fn error(&self, error: &ApiError, event_id: Option<String>) {
        let mut object = error.object();
        object["event_id"] = json!(event_id);
        self.say(json!({ "type": "error", "error": object })).await;
    }

    pub(super) async fn speech_started(&self, item: &str, at: f64) {
        self.say(json!({
            "type": "input_audio_buffer.speech_started",
            "item_id": item,
            "audio_start_ms": millis(at),
        }))
        .await;
    }

    pub(super) async fn committed(&self, ended: &Ended) {
        self.say(json!({
            "type": "input_audio_buffer.committed",
            "item_id": ended.id,
            "previous_item_id": ended.previous,
        }))
        .await;
    }

    /// The words so far, which may still change. A client that reads too
    /// slowly misses some: the next one says all of them again.
    pub(super) fn partial(&self, item: &str, text: &str) {
        let event = json!({
            "type": "speakmux.transcript.partial",
            "item_id": item,
            "transcript": text,
        });
        let _ = self.sender.try_send(self.message(event));
    }

    pub(super) async fn delta(&self, item: &str, text: &str) {
        self.say(json!({
            "type": "conversation.item.input_audio_transcription.delta",
            "item_id": item,
            "content_index": 0,
            "delta": text,
        }))
        .await;
    }

    pub(super) async fn completed(&self, item: &str, phrase: &Phrase) {
        self.say(json!({
            "type": "conversation.item.input_audio_transcription.completed",
            "item_id": item,
            "content_index": 0,
            "transcript": phrase.text,
            "speakmux": {
                "start": phrase.words.first().map(|word| word.start),
                "end": phrase.words.last().map(|word| word.end),
                "language": phrase.language,
                "words": phrase.words.iter().map(word).collect::<Vec<_>>(),
            },
        }))
        .await;
    }

    /// Closes the session with `code`, after everything said before.
    pub(super) async fn close(self, code: u16) {
        let frame = CloseFrame {
            code,
            reason: "".into(),
        };
        let _ = self.sender.send(Message::Close(Some(frame))).await;
    }
}

fn word(word: &Word) -> Value {
    json!({ "word": word.word, "start": word.start, "end": word.end })
}

/// `seconds` in whole milliseconds.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(super) fn millis(seconds: f64) -> u64 {
    // A float that is no time becomes 0, and one too large the largest.
    (seconds * 1_000.0).round() as u64
}

/// Who transcribes a session, as [`Voice::updated`] says it.
#[derive(Clone)]
pub(super) struct Opened {
    provider: String,
    model: String,
    attempts: String,
    language: Option<String>,
    /// Whether it ends phrases at pauses.
    finds_pauses: bool,
    /// What it costs, for the playground.
    rate: Option<LiveRate>,
}

impl Opened {
    /// `target`, after `attempts`, which `finds_pauses` or not; `language` is
    /// the one it was asked for.
    pub(super) fn of(
        target: &TargetId,
        attempts: &[Attempt],
        finds_pauses: bool,
        language: Option<&str>,
        rate: Option<LiveRate>,
    ) -> Self {
        Self {
            provider: target.provider.clone(),
            model: shown_model(&target.model).to_owned(),
            attempts: attempts_value(attempts),
            language: language.map(str::to_owned),
            finds_pauses,
            rate,
        }
    }
}

/// Writes what `receiver` gives to the client, until there is nothing more
/// or the connection is lost.
pub(super) async fn write(
    mut client: SplitSink<WebSocket, Message>,
    mut receiver: mpsc::Receiver<Message>,
) {
    while let Some(message) = receiver.recv().await {
        if client.send(message).await.is_err() {
            return;
        }
    }
}
