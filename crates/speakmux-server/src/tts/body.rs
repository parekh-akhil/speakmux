//! The JSON body of a speech request, read into a [`Spoken`].

use std::fmt;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use speakmux_core::speech::{AudioFormat, LengthOnly};

use super::fields::{
    Field, Fields, INPUT, INSTRUCTIONS, LANGUAGE, Payload, RESPONSE_FORMAT, SPEED, STREAM_FORMAT,
    VOICE,
};
use crate::error::{ApiError, Code};
use crate::model::MODEL;
use crate::streamed::StreamForm;

/// The slowest and the fastest speaking rate OpenAI's API takes.
const MIN_SPEED: f64 = 0.25;
const MAX_SPEED: f64 = 4.0;

const NOT_JSON: &str = "the request body is not valid JSON";
const NOT_JSON_TYPE: &str = "the request must have `Content-Type: application/json`";
const NOT_AN_OBJECT: &str = "the request body must be a JSON object";
const NOT_TEXT: &str = "this field must be a string";
const MISSING: &str = "this field is required";
const NOTHING_TO_SAY: &str = "`input` must hold text to speak, not only whitespace";
const NO_VOICE: &str = "`voice` must name a voice";
const VOICE_SHAPE: &str = "`voice` must be a string or an object `{\"id\": <string>}`";
const UNKNOWN_FORMAT: &str =
    "`response_format` must be `wav`, `mp3`, `opus`, `flac`, `pcm`, `ogg`, `webm` or `m4a`";
const AAC: &str = "`response_format` `aac` is not supported by the gateway";
const SPEED_RANGE: &str = "`speed` must be a number from 0.25 to 4.0";
const STREAM_FORMATS: &str = "`stream_format` must be `audio` or `sse`";
const NO_EVENTS: &str = "`stream_format` `sse` is not available: `[streaming]` is off on this \
                         gateway; leave the field out for the whole audio";

/// A speech request as its body gives it, checked. Its `Debug` output gives
/// the lengths of the text and of the instructions, not what they say.
pub(super) struct Spoken {
    pub(super) model: String,
    pub(super) input: String,
    /// `None` when the request names none.
    pub(super) voice: Option<String>,
    /// The format asked for, or `default_speech_format` when none was.
    pub(super) format: AudioFormat,
    pub(super) speed: Option<f32>,
    pub(super) language: Option<String>,
    pub(super) instructions: Option<String>,
    /// How the client wants the speech sent on while it is made; `None` for
    /// a whole answer.
    pub(super) stream: Option<StreamForm>,
}

impl fmt::Debug for Spoken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let instructions = self.instructions.as_deref().map(LengthOnly);
        f.debug_struct("Spoken")
            .field("model", &self.model)
            .field("input", &LengthOnly(&self.input))
            .field("voice", &self.voice)
            .field("format", &self.format)
            .field("speed", &self.speed)
            .field("language", &self.language)
            .field("instructions", &instructions)
            .field("stream", &self.stream)
            .finish()
    }
}

/// Checks the fields of the body of a speech request, with `default` as
/// the format when it names none. While `streaming` is off, a
/// `stream_format` of `audio` asks for nothing that a whole answer is not,
/// and `sse` is refused.
///
/// # Errors
///
/// Returns `invalid_request` for a body that is not a JSON object sent as
/// `application/json`, a field of the wrong type, a missing `model` or
/// `input`, a `voice` that is neither a string nor an object with a string
/// `id`, an `input` or voice of whitespace only, a `speed`
/// out of range, a `stream_format` the gateway does not know or give and a
/// `response_format` the gateway does not know; and `unsupported_format`
/// for `aac`. Each names its field when there is one. When several fields
/// are wrong, the error is that of the first of `model`, `input`, `voice`,
/// `stream_format`, `response_format`, `speed`, `language` and
/// `instructions`. A missing `voice` is not refused here: only the model
/// says whether there is a default one ([`no_voice`]).
pub(super) fn read(
    body: Result<Json<Payload>, JsonRejection>,
    default: AudioFormat,
    streaming: bool,
) -> Result<Spoken, ApiError> {
    let Json(Payload::Object(fields)) = body.map_err(|rejection| rejected(&rejection))? else {
        return Err(ApiError::new(Code::InvalidRequest, NOT_AN_OBJECT));
    };
    let Fields {
        model,
        input,
        voice,
        response_format,
        speed: speed_field,
        language,
        instructions,
        stream_format,
    } = fields;
    let model = required(model, MODEL)?;
    let input = required(input, INPUT)?;
    if input.trim().is_empty() {
        return Err(invalid(NOTHING_TO_SAY, INPUT));
    }
    let voice = voice_id(voice)?;
    if voice
        .as_deref()
        .is_some_and(|voice| voice.trim().is_empty())
    {
        return Err(invalid(NO_VOICE, VOICE));
    }
    let stream = stream(text(stream_format, STREAM_FORMAT)?.as_deref(), streaming)?;
    Ok(Spoken {
        model,
        input,
        voice,
        format: format(text(response_format, RESPONSE_FORMAT)?.as_deref(), default)?,
        speed: speed(speed_field)?,
        language: not_empty(text(language, LANGUAGE)?),
        instructions: not_empty(text(instructions, INSTRUCTIONS)?),
        stream,
    })
}

/// The error of a request without a `voice` to a model without a default
/// one.
pub(super) fn no_voice() -> ApiError {
    invalid(MISSING, VOICE)
}

/// The error of a body the JSON extractor refused. A body over the limit
/// never reaches it: the body is read whole, within the limit, first.
fn rejected(rejection: &JsonRejection) -> ApiError {
    match rejection {
        JsonRejection::MissingJsonContentType(_) => {
            ApiError::new(Code::InvalidRequest, NOT_JSON_TYPE)
        }
        _ => ApiError::new(Code::InvalidRequest, NOT_JSON),
    }
}

/// `text`, unless it is empty.
fn not_empty(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.is_empty())
}

/// The voice, when there is one: a string, or the `id` of an object, as the
/// OpenAI API writes a custom voice. Any other member of the object is
/// skipped, as an unknown field of the body is.
fn voice_id(voice: Field) -> Result<Option<String>, ApiError> {
    match voice {
        Field::Null => Ok(None),
        Field::Text(voice) => Ok(Some(voice)),
        Field::Object { id } => match *id {
            Field::Text(id) => Ok(Some(id)),
            _ => Err(invalid(VOICE_SHAPE, VOICE)),
        },
        Field::Number(_) | Field::Other => Err(invalid(VOICE_SHAPE, VOICE)),
    }
}

fn invalid(message: &'static str, param: &'static str) -> ApiError {
    ApiError::new(Code::InvalidRequest, message).with_param(param)
}

/// The string field `name`; `None` when it is absent or `null`.
fn text(field: Field, name: &'static str) -> Result<Option<String>, ApiError> {
    match field {
        Field::Null => Ok(None),
        Field::Text(text) => Ok(Some(text)),
        Field::Number(_) | Field::Object { .. } | Field::Other => Err(invalid(NOT_TEXT, name)),
    }
}

/// The string field `name`, which must be there.
fn required(field: Field, name: &'static str) -> Result<String, ApiError> {
    text(field, name)?.ok_or_else(|| invalid(MISSING, name))
}

/// The format named `written`, or `default` when none is. `pcm` is 16-bit
/// PCM at 24000 Hz, as OpenAI gives it.
fn format(written: Option<&str>, default: AudioFormat) -> Result<AudioFormat, ApiError> {
    match written {
        None => Ok(default),
        Some("aac") => Err(ApiError::new(Code::UnsupportedFormat, AAC).with_param(RESPONSE_FORMAT)),
        Some(name) => {
            AudioFormat::from_name(name).ok_or_else(|| invalid(UNKNOWN_FORMAT, RESPONSE_FORMAT))
        }
    }
}

/// The form `written`, one of the two of the OpenAI API, asks for.
fn stream(written: Option<&str>, streaming: bool) -> Result<Option<StreamForm>, ApiError> {
    match written {
        None => Ok(None),
        Some("audio") => Ok(streaming.then_some(StreamForm::Audio)),
        Some("sse") if streaming => Ok(Some(StreamForm::Events)),
        Some("sse") => Err(invalid(NO_EVENTS, STREAM_FORMAT)),
        Some(_) => Err(invalid(STREAM_FORMATS, STREAM_FORMAT)),
    }
}

/// The `speed`, a number from [`MIN_SPEED`] to [`MAX_SPEED`].
fn speed(field: Field) -> Result<Option<f32>, ApiError> {
    let speed = match field {
        Field::Null => return Ok(None),
        Field::Number(number) => Some(number),
        Field::Text(_) | Field::Object { .. } | Field::Other => None,
    };
    let speed = speed.filter(|speed| (MIN_SPEED..=MAX_SPEED).contains(speed));
    // Within the range, the value fits an `f32` up to its precision.
    speed
        .map(|speed| Some(speed as f32))
        .ok_or_else(|| invalid(SPEED_RANGE, SPEED))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_gives_the_length_of_the_users_text() {
        let spoken = Spoken {
            model: "speak".to_owned(),
            input: "zq-text".to_owned(),
            voice: Some("troy".to_owned()),
            format: AudioFormat::Wav,
            speed: None,
            language: None,
            instructions: Some("zq-manner".to_owned()),
            stream: None,
        };

        let debug = format!("{spoken:?}");

        assert!(!debug.contains("zq"), "{debug}");
        assert!(debug.contains("input: 7 bytes"), "{debug}");
        assert!(debug.contains("instructions: Some(9 bytes)"), "{debug}");
    }
}
