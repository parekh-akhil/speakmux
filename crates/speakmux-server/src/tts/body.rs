//! The JSON body of a speech request, read into a [`Spoken`].

use std::fmt;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use serde_json::{Map, Value};
use speakmux_core::speech::{AudioFormat, LengthOnly};

use crate::error::{ApiError, Code};
use crate::model::MODEL;

const INPUT: &str = "input";
const VOICE: &str = "voice";
const RESPONSE_FORMAT: &str = "response_format";
const SPEED: &str = "speed";
const LANGUAGE: &str = "language";
const INSTRUCTIONS: &str = "instructions";
const STREAM_FORMAT: &str = "stream_format";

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
/// The member that names a voice written as an object.
const VOICE_ID: &str = "id";
const UNKNOWN_FORMAT: &str =
    "`response_format` must be `wav`, `mp3`, `opus`, `flac`, `pcm`, `ogg`, `webm` or `m4a`";
const AAC: &str = "`response_format` `aac` is not supported by the gateway";
const SPEED_RANGE: &str = "`speed` must be a number from 0.25 to 4.0";
const STREAM_FORMATS: &str =
    "`stream_format` must be `audio`: the answer is the audio, not server-sent events";

/// A speech request as its body gives it, checked. Its `Debug` output gives
/// the lengths of the text and of the instructions, not what they say.
pub(super) struct Spoken {
    pub(super) model: String,
    pub(super) input: String,
    pub(super) voice: String,
    /// The format asked for, or `default_speech_format` when none was.
    pub(super) format: AudioFormat,
    pub(super) speed: Option<f32>,
    pub(super) language: Option<String>,
    pub(super) instructions: Option<String>,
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
            .finish()
    }
}

/// Reads and checks the body of a speech request, with `default` as the
/// format when it names none.
///
/// # Errors
///
/// Returns `invalid_request` for a body that is not a JSON object sent as
/// `application/json`, a field of the wrong type, a missing `model`,
/// `input` or `voice`, a `voice` that is neither a string nor an object
/// with a string `id`, an `input` or voice of whitespace only, a `speed`
/// out of range, a `stream_format` other than `audio` and a
/// `response_format` the gateway does not know; and `unsupported_format`
/// for `aac`. Each names its field when there is one.
pub(super) fn read(
    body: Result<Json<Value>, JsonRejection>,
    default: AudioFormat,
) -> Result<Spoken, ApiError> {
    let Json(body) = body.map_err(|rejection| rejected(&rejection))?;
    let Value::Object(body) = body else {
        return Err(ApiError::new(Code::InvalidRequest, NOT_AN_OBJECT));
    };
    let model = required(&body, MODEL)?;
    let input = required(&body, INPUT)?;
    if input.trim().is_empty() {
        return Err(invalid(NOTHING_TO_SAY, INPUT));
    }
    let voice = voice(&body)?;
    if voice.trim().is_empty() {
        return Err(invalid(NO_VOICE, VOICE));
    }
    if text(&body, STREAM_FORMAT)?.is_some_and(|stream| stream != "audio") {
        return Err(invalid(STREAM_FORMATS, STREAM_FORMAT));
    }
    Ok(Spoken {
        model: model.to_owned(),
        input: input.to_owned(),
        voice: voice.to_owned(),
        format: format(text(&body, RESPONSE_FORMAT)?, default)?,
        speed: speed(&body)?,
        language: not_empty(text(&body, LANGUAGE)?),
        instructions: not_empty(text(&body, INSTRUCTIONS)?),
    })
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

/// `text` as an owned string, unless it is absent or empty.
fn not_empty(text: Option<&str>) -> Option<String> {
    text.filter(|text| !text.is_empty()).map(str::to_owned)
}

/// The voice: a string, or the `id` of an object, as the OpenAI API writes
/// a custom voice. Any other member of the object is skipped, as an unknown
/// field of the body is.
fn voice(body: &Map<String, Value>) -> Result<&str, ApiError> {
    match body.get(VOICE) {
        None | Some(Value::Null) => Err(invalid(MISSING, VOICE)),
        Some(Value::String(voice)) => Ok(voice),
        Some(Value::Object(object)) => match object.get(VOICE_ID) {
            Some(Value::String(id)) => Ok(id),
            _ => Err(invalid(VOICE_SHAPE, VOICE)),
        },
        Some(_) => Err(invalid(VOICE_SHAPE, VOICE)),
    }
}

fn invalid(message: &'static str, param: &'static str) -> ApiError {
    ApiError::new(Code::InvalidRequest, message).with_param(param)
}

/// The string field `name`; `None` when it is absent or `null`.
fn text<'a>(body: &'a Map<String, Value>, name: &'static str) -> Result<Option<&'a str>, ApiError> {
    match body.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(invalid(NOT_TEXT, name)),
    }
}

/// The string field `name`, which must be there.
fn required<'a>(body: &'a Map<String, Value>, name: &'static str) -> Result<&'a str, ApiError> {
    text(body, name)?.ok_or_else(|| invalid(MISSING, name))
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

/// The `speed`, a number from [`MIN_SPEED`] to [`MAX_SPEED`].
fn speed(body: &Map<String, Value>) -> Result<Option<f32>, ApiError> {
    let speed = match body.get(SPEED) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Number(number)) => number.as_f64(),
        Some(_) => None,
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
            voice: "troy".to_owned(),
            format: AudioFormat::Wav,
            speed: None,
            language: None,
            instructions: Some("zq-manner".to_owned()),
        };

        let debug = format!("{spoken:?}");

        assert!(!debug.contains("zq"), "{debug}");
        assert!(debug.contains("input: 7 bytes"), "{debug}");
        assert!(debug.contains("instructions: Some(9 bytes)"), "{debug}");
    }
}
