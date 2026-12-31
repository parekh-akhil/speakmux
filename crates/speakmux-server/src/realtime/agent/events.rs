//! What the gateway says during a conversation, in the shapes of OpenAI's
//! Realtime API.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use speakmux_providers::chat::Role;
use tokio::time::{Instant, timeout};

use super::super::items::Ended;
use super::super::voice::Voice;
use super::settings::Settings;
use super::sound::{RATE, millis};
use crate::error::ApiError;

/// How long an event may wait for a client that reads no more.
const PATIENCE: Duration = Duration::from_secs(20);

/// Where the events of one conversation go.
pub(super) struct Events {
    voice: Voice,
    /// The part of the ids that is this session's.
    session: String,
    agent: String,
    answers: u64,
    lost: bool,
}

/// An answer the client is told of.
pub(super) struct Answering {
    id: String,
    /// The id of its item.
    pub(super) item: String,
    previous: Option<String>,
    began: Instant,
    /// The time until its first sound, in milliseconds.
    first_ms: Option<u64>,
    /// Whether the client knows its item.
    shown: bool,
    /// The bytes of its audio.
    bytes: u64,
}

/// Why an answer ended early.
pub(super) enum Stopped {
    /// The person spoke.
    Interrupted,
    /// The client asked for it.
    Cancelled,
    /// The session is over.
    Over,
    Failed(ApiError),
}

impl Answering {
    /// How long its audio plays, in milliseconds.
    pub(super) fn millis(&self) -> u64 {
        millis(self.bytes, RATE)
    }
}

impl Events {
    pub(super) fn new(voice: Voice, session: &str, agent: &str) -> Self {
        Self {
            voice,
            session: session.to_owned(),
            agent: agent.to_owned(),
            answers: 0,
            lost: false,
        }
    }

    /// Whether the client takes no more events.
    pub(super) fn lost(&self) -> bool {
        self.lost
    }

    pub(super) fn into_voice(self) -> Voice {
        self.voice
    }

    async fn say(&mut self, event: Value) {
        if !self.lost {
            self.lost = timeout(PATIENCE, self.voice.say(event)).await.is_err();
        }
    }

    fn session(&self, settings: &Settings) -> Value {
        let mut session = settings.shown();
        session["id"] = json!(format!("sess_{}", self.session));
        session["object"] = json!("realtime.session");
        session["type"] = json!("realtime");
        session["model"] = json!(self.agent);
        session
    }

    pub(super) async fn created(&mut self, settings: &Settings) {
        let session = self.session(settings);
        self.say(json!({ "type": "session.created", "session": session }))
            .await;
    }

    pub(super) async fn updated(&mut self, settings: &Settings) {
        let session = self.session(settings);
        self.say(json!({ "type": "session.updated", "session": session }))
            .await;
    }

    pub(super) async fn error(&mut self, error: &ApiError, event_id: Option<String>) {
        let mut object = error.object();
        object["event_id"] = json!(event_id);
        self.say(json!({ "type": "error", "error": object })).await;
    }

    /// The person began to speak in `item`, at `at` when that is known.
    pub(super) async fn started(&mut self, item: &str, at: Option<u64>) {
        self.say(json!({
            "type": "input_audio_buffer.speech_started",
            "item_id": item,
            "audio_start_ms": at,
        }))
        .await;
    }

    pub(super) async fn stopped(&mut self, item: &str, at: Option<u64>) {
        self.say(json!({
            "type": "input_audio_buffer.speech_stopped",
            "item_id": item,
            "audio_end_ms": at,
        }))
        .await;
    }

    /// The phrase `ended` is an item of the conversation now.
    pub(super) async fn committed(&mut self, ended: &Ended) {
        self.say(json!({
            "type": "input_audio_buffer.committed",
            "item_id": ended.id,
            "previous_item_id": ended.previous,
        }))
        .await;
        let content = json!([{ "type": "input_audio", "transcript": null }]);
        self.item(ended, message(&ended.id, "user", "completed", &content))
            .await;
    }

    /// The message `text` of `role` is the item `item` now.
    pub(super) async fn added(&mut self, item: &Ended, role: Role, text: &str) {
        let (role, kind) = match role {
            Role::Assistant => ("assistant", "output_text"),
            _ => ("user", "input_text"),
        };
        let content = json!([{ "type": kind, "text": text }]);
        self.item(item, message(&item.id, role, "completed", &content))
            .await;
    }

    /// An item that is there whole.
    async fn item(&mut self, place: &Ended, item: Value) {
        for kind in ["conversation.item.added", "conversation.item.done"] {
            self.say(json!({
                "type": kind, "previous_item_id": place.previous, "item": item,
            }))
            .await;
        }
    }

    pub(super) fn partial(&self, item: &str, text: &str) {
        self.voice.partial(item, text);
    }

    pub(super) async fn delta(&mut self, item: &str, text: &str) {
        self.say(json!({
            "type": "conversation.item.input_audio_transcription.delta",
            "item_id": item,
            "content_index": 0,
            "delta": text,
        }))
        .await;
    }

    pub(super) async fn completed(&mut self, item: &str, text: &str) {
        self.say(json!({
            "type": "conversation.item.input_audio_transcription.completed",
            "item_id": item,
            "content_index": 0,
            "transcript": text,
        }))
        .await;
    }

    /// The words of `item` will not come.
    pub(super) async fn missed(&mut self, item: &str, error: &ApiError) {
        self.say(json!({
            "type": "conversation.item.input_audio_transcription.failed",
            "item_id": item,
            "content_index": 0,
            "error": error.object(),
        }))
        .await;
    }

    pub(super) async fn truncated(&mut self, item: &str, ms: u64) {
        self.say(json!({
            "type": "conversation.item.truncated",
            "item_id": item,
            "content_index": 0,
            "audio_end_ms": ms,
        }))
        .await;
    }

    fn response(id: &str, status: &str) -> Value {
        json!({
            "id": id,
            "object": "realtime.response",
            "status": status,
            "status_details": null,
            "output": [],
            "output_modalities": ["audio"],
            "usage": null,
        })
    }

    /// The agent begins to answer in `item`.
    pub(super) async fn answers(&mut self, item: Ended) -> Answering {
        self.answers += 1;
        let id = format!("resp_{}_{}", self.session, self.answers);
        let response = Self::response(&id, "in_progress");
        self.say(json!({ "type": "response.created", "response": response }))
            .await;
        Answering {
            id,
            item: item.id,
            previous: item.previous,
            began: Instant::now(),
            first_ms: None,
            shown: false,
            bytes: 0,
        }
    }

    /// `event` about the content of `answering`.
    async fn of_content(&mut self, answering: &Answering, kind: &str, more: Value) {
        let mut event = more;
        event["type"] = json!(kind);
        event["response_id"] = json!(answering.id);
        event["item_id"] = json!(answering.item);
        event["output_index"] = json!(0);
        event["content_index"] = json!(0);
        self.say(event).await;
    }

    async fn output_item(&mut self, answering: &Answering, kind: &str, item: &Value) {
        self.say(json!({
            "type": kind,
            "response_id": answering.id,
            "output_index": 0,
            "item": item,
        }))
        .await;
    }

    async fn conversation_item(&mut self, answering: &Answering, kind: &str, item: &Value) {
        self.say(json!({
            "type": kind, "previous_item_id": answering.previous, "item": item,
        }))
        .await;
    }

    /// The agent says `text` now.
    pub(super) async fn says(&mut self, answering: &mut Answering, text: &str) {
        if !std::mem::replace(&mut answering.shown, true) {
            let item = message(&answering.item, "assistant", "in_progress", &json!([]));
            self.output_item(answering, "response.output_item.added", &item)
                .await;
            self.conversation_item(answering, "conversation.item.added", &item)
                .await;
            let part = json!({ "part": { "type": "audio", "transcript": "" } });
            self.of_content(answering, "response.content_part.added", part)
                .await;
        }
        let delta = json!({ "delta": text });
        self.of_content(answering, "response.output_audio_transcript.delta", delta)
            .await;
    }

    /// `audio`, the next of the answer.
    pub(super) async fn sounds(&mut self, answering: &mut Answering, audio: &[u8]) {
        let began = answering.began;
        answering
            .first_ms
            .get_or_insert_with(|| crate::log::millis(began.elapsed()));
        answering.bytes += audio.len() as u64;
        let delta = json!({ "delta": STANDARD.encode(audio) });
        self.of_content(answering, "response.output_audio.delta", delta)
            .await;
    }

    /// The answer is over, having said `text`, or was `stopped` before.
    pub(super) async fn over(
        &mut self,
        answering: Answering,
        text: &str,
        stopped: Option<Stopped>,
    ) {
        let (status, details) = match stopped {
            None => ("completed", Value::Null),
            Some(Stopped::Failed(error)) => (
                "failed",
                json!({ "type": "failed", "error": error.object() }),
            ),
            Some(Stopped::Interrupted) => cancelled("turn_detected"),
            Some(Stopped::Cancelled | Stopped::Over) => cancelled("client_cancelled"),
        };
        let mut response = Self::response(&answering.id, status);
        response["status_details"] = details;
        response["speakmux"] = json!({
            "first_audio_ms": answering.first_ms,
            "audio_ms": answering.millis(),
        });
        if answering.shown {
            self.of_content(&answering, "response.output_audio.done", json!({}))
                .await;
            let transcript = json!({ "transcript": text });
            self.of_content(
                &answering,
                "response.output_audio_transcript.done",
                transcript,
            )
            .await;
            let part = json!({ "type": "audio", "transcript": text });
            self.of_content(
                &answering,
                "response.content_part.done",
                json!({ "part": part }),
            )
            .await;
            let whole = if status == "completed" {
                "completed"
            } else {
                "incomplete"
            };
            let content = json!([{ "type": "output_audio", "transcript": text }]);
            let item = message(&answering.item, "assistant", whole, &content);
            self.output_item(&answering, "response.output_item.done", &item)
                .await;
            self.conversation_item(&answering, "conversation.item.done", &item)
                .await;
            response["output"] = json!([item]);
        }
        self.say(json!({ "type": "response.done", "response": response }))
            .await;
    }
}

fn cancelled(reason: &str) -> (&'static str, Value) {
    (
        "cancelled",
        json!({ "type": "cancelled", "reason": reason }),
    )
}

fn message(id: &str, role: &str, status: &str, content: &Value) -> Value {
    json!({
        "id": id,
        "object": "realtime.item",
        "type": "message",
        "role": role,
        "status": status,
        "content": content,
    })
}
