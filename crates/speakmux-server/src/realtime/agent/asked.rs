//! What a client sends during a conversation, in the shapes of OpenAI's
//! Realtime API.

use bytes::Bytes;
use serde::Deserialize;
use serde_json::Value;
use speakmux_providers::chat::Role;

use super::super::asked::{NO_CLEAR, NOT_AUDIO, NOT_JSON, audio_of, event_id, invalid};
use super::settings::check_length;
use crate::error::{ApiError, Code};

/// The longest id of an item a client may choose.
const MAX_ID: usize = 64;

const UNKNOWN: &str = "this gateway takes `session.update`, `input_audio_buffer.append`, \
                       `input_audio_buffer.commit`, `response.create`, `response.cancel`, \
                       `conversation.item.create` and `conversation.item.truncate` for a voice \
                       agent";
const NOT_ITEM: &str = "`item` must be a `message` of the role `user` or `assistant` whose \
                        `content` is text";
const NOT_OWN: &str = "an answer is always to the conversation of the session: leave out `input` \
                       and `conversation`";
const NOT_CUT: &str = "`conversation.item.truncate` needs the `item_id` of an answer and \
                       `audio_end_ms`, a whole number";

/// What the client wants.
#[derive(Debug)]
pub(super) enum Asked {
    /// The settings of `session.update`.
    Update(Option<Value>),
    /// Audio, whole samples of it.
    Append(Bytes),
    /// The end of a phrase.
    Commit,
    /// An answer now, with these instructions for it alone.
    Answer(Option<String>),
    /// The end of the answer under way.
    Cancel,
    /// A message, with the id the client chose.
    Add {
        id: Option<String>,
        role: Role,
        text: String,
    },
    /// The person heard an answer only up to a time.
    Truncate { id: String, ms: u64 },
}

/// One message of the client.
#[derive(Debug)]
pub(super) struct Sent {
    pub(super) asked: Result<Asked, ApiError>,
    /// The id the client gave it, for an error about it.
    pub(super) event_id: Option<String>,
}

#[derive(Deserialize)]
struct Fields {
    #[serde(rename = "type")]
    kind: String,
    event_id: Option<Value>,
    audio: Option<Value>,
    session: Option<Value>,
    #[serde(default)]
    response: Value,
    #[serde(default)]
    item: Value,
    #[serde(default)]
    item_id: Value,
    #[serde(default)]
    audio_end_ms: Value,
}

/// Reads one message.
pub(super) fn read(text: &str) -> Sent {
    let Ok(fields) = serde_json::from_str::<Fields>(text) else {
        return Sent {
            asked: Err(invalid(NOT_JSON)),
            event_id: None,
        };
    };
    let event_id = event_id(fields.event_id.clone());
    Sent {
        asked: asked(fields),
        event_id,
    }
}

fn asked(fields: Fields) -> Result<Asked, ApiError> {
    match fields.kind.as_str() {
        "session.update" => Ok(Asked::Update(fields.session)),
        "input_audio_buffer.append" => fields
            .audio
            .as_ref()
            .and_then(Value::as_str)
            .and_then(audio_of)
            .map(Asked::Append)
            .ok_or_else(|| invalid(NOT_AUDIO).with_param("audio")),
        "input_audio_buffer.commit" => Ok(Asked::Commit),
        "input_audio_buffer.clear" => Err(ApiError::new(Code::UnsupportedCapability, NO_CLEAR)),
        "response.create" => answer(&fields.response),
        "response.cancel" => Ok(Asked::Cancel),
        "conversation.item.create" => {
            added(&fields.item).ok_or_else(|| invalid(NOT_ITEM).with_param("item"))
        }
        "conversation.item.truncate" => {
            let id = fields.item_id.as_str().map(str::to_owned);
            id.zip(fields.audio_end_ms.as_u64())
                .map(|(id, ms)| Asked::Truncate { id, ms })
                .ok_or_else(|| invalid(NOT_CUT))
        }
        _ => Err(invalid(UNKNOWN).with_param("type")),
    }
}

fn answer(response: &Value) -> Result<Asked, ApiError> {
    let conversation = &response["conversation"];
    let own = conversation.is_null() || conversation == "auto";
    if !own || !response["input"].is_null() {
        return Err(ApiError::new(Code::UnsupportedCapability, NOT_OWN).with_param("response"));
    }
    match &response["instructions"] {
        Value::Null => Ok(Asked::Answer(None)),
        Value::String(text) => {
            check_length(Some(text))?;
            Ok(Asked::Answer(Some(text.clone())))
        }
        _ => Err(invalid("this field must be a string").with_param("response.instructions")),
    }
}

/// The message of `item`, when it is one of text.
fn added(item: &Value) -> Option<Asked> {
    if item["type"] != "message" {
        return None;
    }
    let role = match item["role"].as_str()? {
        "user" => Role::User,
        "assistant" => Role::Assistant,
        _ => return None,
    };
    let parts = item["content"].as_array()?.iter().map(|part| {
        matches!(
            part["type"].as_str()?,
            "input_text" | "output_text" | "text"
        )
        .then(|| part["text"].as_str())
        .flatten()
    });
    let text = parts.collect::<Option<Vec<_>>>()?.join(" ");
    let id = match &item["id"] {
        Value::Null => None,
        id => Some(
            id.as_str()
                .filter(|id| (1..=MAX_ID).contains(&id.len()))?
                .to_owned(),
        ),
    };
    (!text.trim().is_empty()).then_some(Asked::Add { id, role, text })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use serde_json::json;

    use super::*;

    fn refused(message: &Value) -> &'static str {
        let sent = read(&message.to_string());
        sent.asked.unwrap_err().code().as_str()
    }

    #[test]
    fn a_message_of_text_is_read() {
        let sent = read(
            &json!({
                "type": "conversation.item.create",
                "event_id": "e1",
                "item": {
                    "id": "mine", "type": "message", "role": "user",
                    "content": [
                        { "type": "input_text", "text": "Hello" },
                        { "type": "input_text", "text": "there" },
                    ],
                },
            })
            .to_string(),
        );
        assert_eq!(sent.event_id.as_deref(), Some("e1"));
        let Ok(Asked::Add { id, role, text }) = sent.asked else {
            panic!("no message");
        };
        assert_eq!(id.as_deref(), Some("mine"));
        assert_eq!((role, text.as_str()), (Role::User, "Hello there"));
    }

    #[test]
    fn what_cannot_be_done_is_an_error() {
        let message = |role: &str, content: Value| {
            json!({
                "type": "conversation.item.create",
                "item": { "type": "message", "role": role, "content": content },
            })
        };
        let text = json!([{ "type": "input_text", "text": "x" }]);
        for wrong in [
            json!({ "type": "zq" }),
            json!({ "type": "conversation.item.create" }),
            message("system", text.clone()),
            message("user", json!([{ "type": "input_audio", "audio": "" }])),
            message("user", json!([])),
            json!({ "type": "conversation.item.truncate", "item_id": "a" }),
            json!({ "type": "response.create", "response": { "instructions": 1 } }),
        ] {
            assert_eq!(refused(&wrong), "invalid_request", "{wrong}");
        }
        for wrong in [
            json!({ "type": "input_audio_buffer.clear" }),
            json!({ "type": "response.create", "response": { "conversation": "none" } }),
            json!({ "type": "response.create", "response": { "input": [] } }),
        ] {
            assert_eq!(refused(&wrong), "unsupported_capability", "{wrong}");
        }
    }
}
