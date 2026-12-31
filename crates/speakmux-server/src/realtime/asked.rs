//! What a client sends during a session: each message one JSON object with a
//! `type`, as OpenAI's Realtime API takes it.

use axum::extract::ws::{Message, Utf8Bytes, WebSocket};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use futures_util::StreamExt;
use futures_util::stream::SplitStream;
use serde::Deserialize;
use serde_json::Value;

use crate::error::{ApiError, Code};

/// The longest message that is read, 1 MiB: about 16 seconds of audio at
/// 24 kHz.
const MAX_MESSAGE: usize = 1_024 * 1_024;

/// The longest message that is received at all: past [`MAX_MESSAGE`] a client
/// gets an error and goes on, past this it is cut off.
pub(super) const MAX_RECEIVED: usize = 4 * MAX_MESSAGE;

/// The longest id of a client's event that an error repeats.
const MAX_EVENT_ID: usize = 512;

pub(super) const NOT_JSON: &str = "a message must be the text of a JSON object with a `type`";
const TOO_LONG: &str = "a message may have at most 1 MiB; send the audio in shorter pieces";
const UNKNOWN: &str = "this gateway takes `session.update`, `input_audio_buffer.append` and \
                       `input_audio_buffer.commit`";
pub(super) const NO_CLEAR: &str = "audio is passed on as it arrives, so it cannot be taken back; end the \
                        phrase with `input_audio_buffer.commit` and ignore its words";
pub(super) const NOT_AUDIO: &str =
    "`audio` must be base64 of PCM audio with whole samples of 16 bits";

/// What the client wants.
#[derive(Debug)]
pub(super) enum Asked {
    /// The settings of `session.update`.
    Update(Option<Value>),
    /// Audio, whole samples of it.
    Append(Bytes),
    /// The end of a phrase.
    Commit,
}

/// One message of the client.
#[derive(Debug)]
pub(super) struct Sent {
    pub(super) asked: Result<Asked, ApiError>,
    /// The id the client gave it, for an error about it.
    pub(super) event_id: Option<String>,
}

/// What came from the client; a message is a [`Sent`] once it is read.
#[derive(Debug)]
pub(super) enum Got<S = Sent> {
    Sent(S),
    /// The client closed the session.
    Closed,
    /// The connection was lost.
    Lost,
}

/// Waits for what the client sends next. The future may be dropped and made
/// again: nothing is lost.
pub(super) async fn next(reader: &mut SplitStream<WebSocket>) -> Got {
    match message(reader).await {
        Got::Sent(text) => Got::Sent(match &text {
            Ok(text) => read(text),
            Err(error) => Sent {
                asked: Err(error.clone()),
                event_id: None,
            },
        }),
        Got::Closed => Got::Closed,
        Got::Lost => Got::Lost,
    }
}

/// The text of the next message, or why it is not one that is read. The
/// future may be dropped as that of [`next`].
pub(super) async fn message(
    reader: &mut SplitStream<WebSocket>,
) -> Got<Result<Utf8Bytes, ApiError>> {
    loop {
        match reader.next().await {
            None | Some(Err(_)) => return Got::Lost,
            Some(Ok(Message::Close(_))) => return Got::Closed,
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            Some(Ok(Message::Binary(_))) => {
                return Got::Sent(Err(invalid(NOT_JSON)));
            }
            Some(Ok(Message::Text(text))) if text.len() > MAX_MESSAGE => {
                return Got::Sent(Err(ApiError::new(Code::InputTooLarge, TOO_LONG)));
            }
            Some(Ok(Message::Text(text))) => return Got::Sent(Ok(text)),
        }
    }
}

pub(super) fn invalid(message: &'static str) -> ApiError {
    ApiError::new(Code::InvalidRequest, message)
}

/// The fields of the messages this gateway takes.
#[derive(Deserialize)]
struct Fields {
    #[serde(rename = "type")]
    kind: String,
    event_id: Option<Value>,
    audio: Option<Value>,
    session: Option<Value>,
}

/// Reads one message.
fn read(text: &str) -> Sent {
    let Ok(fields) = serde_json::from_str::<Fields>(text) else {
        return Sent {
            asked: Err(invalid(NOT_JSON)),
            event_id: None,
        };
    };
    let asked = match fields.kind.as_str() {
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
        _ => Err(invalid(UNKNOWN).with_param("type")),
    };
    Sent {
        asked,
        event_id: event_id(fields.event_id),
    }
}

/// The id of a client's event, when an error may repeat it.
pub(super) fn event_id(sent: Option<Value>) -> Option<String> {
    match sent {
        Some(Value::String(id)) if id.len() <= MAX_EVENT_ID => Some(id),
        _ => None,
    }
}

/// The audio of `base64`, when it has whole samples.
pub(super) fn audio_of(base64: &str) -> Option<Bytes> {
    let audio = STANDARD.decode(base64).ok()?;
    (!audio.is_empty() && audio.len() % 2 == 0).then(|| Bytes::from(audio))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn code(text: &str) -> String {
        let error = read(text).asked.unwrap_err();
        error.object()["code"].as_str().unwrap().to_owned()
    }

    #[test]
    fn audio_is_read_from_base64() {
        for text in [
            r#"{"type":"input_audio_buffer.append","audio":"//8AAQ==","event_id":"e1"}"#,
            r#"{"type":"input_audio_buffer.append","audio":"\/\/8AAQ==","event_id":"e1"}"#,
        ] {
            let sent = read(text);
            let Ok(Asked::Append(audio)) = sent.asked else {
                panic!("{text}");
            };
            assert_eq!(audio, [0xff, 0xff, 0, 1].as_slice());
            assert_eq!(sent.event_id.as_deref(), Some("e1"));
        }
    }

    #[test]
    fn what_cannot_be_read_is_an_error() {
        for text in [
            "",
            "[]",
            "{}",
            r#"{"type":7}"#,
            r#"{"type":"response.create"}"#,
            r#"{"type":"input_audio_buffer.append"}"#,
            r#"{"type":"input_audio_buffer.append","audio":7}"#,
            r#"{"type":"input_audio_buffer.append","audio":""}"#,
            r#"{"type":"input_audio_buffer.append","audio":"AA=="}"#,
            r#"{"type":"input_audio_buffer.append","audio":"not base64"}"#,
        ] {
            assert_eq!(code(text), "invalid_request", "{text}");
        }
        assert_eq!(
            code(r#"{"type":"input_audio_buffer.clear"}"#),
            "unsupported_capability"
        );
    }

    #[test]
    fn an_id_that_is_no_short_text_is_not_repeated() {
        let long = format!(r#"{{"type":"zq","event_id":"{}"}}"#, "x".repeat(600));
        for text in [long.as_str(), r#"{"type":"zq","event_id":7}"#] {
            assert_eq!(read(text).event_id, None);
        }
    }
}
