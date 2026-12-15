//! The JSON body of a speech request, read into a [`Spoken`].

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use serde_json::{Map, Value};
use speakmux_core::speech::AudioFormat;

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
const TOO_LARGE: &str = "the request body is larger than `max_request_bytes`";
const NOT_AN_OBJECT: &str = "the request body must be a JSON object";
const NOT_TEXT: &str = "this field must be a string";
const MISSING: &str = "this field is required";
const NOTHING_TO_SAY: &str = "`input` must hold text to speak, not only whitespace";
const NO_VOICE: &str = "`voice` must name a voice";
const UNKNOWN_FORMAT: &str =
    "`response_format` must be `wav`, `mp3`, `opus`, `flac`, `pcm`, `ogg`, `webm` or `m4a`";
const AAC: &str = "`response_format` `aac` is not supported by the gateway";
const SPEED_RANGE: &str = "`speed` must be a number from 0.25 to 4.0";
const STREAM_FORMATS: &str =
    "`stream_format` must be `audio`: the answer is the audio, not server-sent events";

/// A speech request as its body gives it, checked.
#[derive(Debug)]
pub(super) struct Spoken {
    pub(super) model: String,
    pub(super) input: String,
    pub(super) voice: String,
    /// The format asked for, or `default_speech_format` when none was.
    pub(super) format: AudioFormat,
    pub(super) speed: Option<f32>,
    pub(super) language: Option<String>,
}

/// Reads and checks the body of a speech request, with `default` as the
/// format when it names none.
///
/// # Errors
///
/// Returns `input_too_large` for a body over `max_request_bytes`;
/// `invalid_request` for a body that is not a JSON object sent as
/// `application/json`, a field of the wrong type, a missing `model`,
/// `input` or `voice`, an `input` or `voice` of whitespace only, a `speed`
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
    let voice = required(&body, VOICE)?;
    if voice.trim().is_empty() {
        return Err(invalid(NO_VOICE, VOICE));
    }
    // Accepted and not used: no adapter has a field for it.
    text(&body, INSTRUCTIONS)?;
    if text(&body, STREAM_FORMAT)?.is_some_and(|stream| stream != "audio") {
        return Err(invalid(STREAM_FORMATS, STREAM_FORMAT));
    }
    Ok(Spoken {
        model: model.to_owned(),
        input: input.to_owned(),
        voice: voice.to_owned(),
        format: format(text(&body, RESPONSE_FORMAT)?, default)?,
        speed: speed(&body)?,
        language: text(&body, LANGUAGE)?
            .filter(|language| !language.is_empty())
            .map(str::to_owned),
    })
}

/// The error of a body the JSON extractor refused: 413 for one over the
/// limit, 400 otherwise.
fn rejected(rejection: &JsonRejection) -> ApiError {
    match rejection {
        JsonRejection::MissingJsonContentType(_) => {
            ApiError::new(Code::InvalidRequest, NOT_JSON_TYPE)
        }
        _ if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            ApiError::new(Code::InputTooLarge, TOO_LARGE)
        }
        _ => ApiError::new(Code::InvalidRequest, NOT_JSON),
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
