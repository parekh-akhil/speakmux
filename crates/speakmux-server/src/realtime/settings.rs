//! The settings of a session, as `session.update` gives them.

use std::fmt;

use serde_json::{Value, json};
use speakmux_core::speech::{LengthOnly, Turns};

use crate::error::{ApiError, Code};

/// The rate of the audio when the client names none, in Hz: OpenAI's.
pub(super) const DEFAULT_RATE: u32 = 24_000;

/// The rates a client may send.
const RATES: [u32; 4] = [8_000, 16_000, 24_000, 48_000];

/// The silence that ends a phrase when the client names none, in
/// milliseconds: OpenAI's.
pub(super) const DEFAULT_SILENCE: u32 = 500;

/// The longest silence a client may name, in milliseconds.
const MAX_SILENCE: u64 = 10_000;

const TYPE: &str = "session.type";
const FORMAT: &str = "session.audio.input.format";
const RATE: &str = "session.audio.input.format.rate";
pub(super) const MODEL: &str = "session.audio.input.transcription.model";
pub(super) const LANGUAGE: &str = "session.audio.input.transcription.language";
const LANGUAGES: &str = "session.audio.input.transcription.languages";
const PROMPT: &str = "session.audio.input.transcription.prompt";
const KEYWORDS: &str = "session.audio.input.transcription.keywords";
const TURNS: &str = "session.audio.input.turn_detection";

/// What a client asked for, checked. Its `Debug` output gives the length of
/// the prompt, not what it says.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Settings {
    pub(super) model: String,
    pub(super) language: Option<String>,
    pub(super) prompt: Option<String>,
    pub(super) sample_rate: u32,
    pub(super) turns: Turns,
}

impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Settings")
            .field("prompt", &self.prompt.as_deref().map(LengthOnly))
            .field("sample_rate", &self.sample_rate)
            .field("turns", &self.turns)
            .finish_non_exhaustive()
    }
}

impl Settings {
    /// Reads `session`, the field of a `session.update`. A field this
    /// gateway does not know is skipped, as OpenAI skips parts it does not
    /// know.
    ///
    /// # Errors
    ///
    /// Returns `invalid_request` or `unsupported_format` naming the field at
    /// fault.
    pub(super) fn read(session: Option<&Value>) -> Result<Self, ApiError> {
        let session = session
            .filter(|session| session.is_object())
            .ok_or_else(|| invalid("`session` must be an object", "session"))?;
        if session["type"] != "transcription" {
            return Err(invalid(
                "`session.type` must be `transcription`, the only kind of session this gateway has",
                TYPE,
            ));
        }
        let input = &session["audio"]["input"];
        let asked = &input["transcription"];
        let model = text(&asked["model"], MODEL)?
            .ok_or_else(|| invalid("a transcription session must name its `model`", MODEL))?;
        Ok(Self {
            model,
            language: language(asked)?,
            prompt: prompt(asked)?,
            sample_rate: rate(&input["format"])?,
            turns: turns(input.get("turn_detection"))?,
        })
    }

    /// The settings as an event says them; `finds_pauses` when the provider
    /// ends phrases at pauses.
    pub(super) fn shown(&self, finds_pauses: bool) -> Value {
        json!({
            "format": { "type": "audio/pcm", "rate": self.sample_rate },
            "transcription": {
                "model": self.model,
                "language": self.language,
                "prompt": self.prompt,
            },
            "turn_detection": match self.turns {
                Turns::Committed => Value::Null,
                Turns::Detected { .. } if !finds_pauses => Value::Null,
                Turns::Detected { silence_ms, .. } => json!({
                    "type": "server_vad",
                    "silence_duration_ms": silence_ms,
                }),
            },
        })
    }
}

pub(super) fn invalid(message: &'static str, param: &'static str) -> ApiError {
    ApiError::new(Code::InvalidRequest, message).with_param(param)
}

/// The text of `value`; `None` when it is absent, `null` or only space.
pub(super) fn text(value: &Value, param: &'static str) -> Result<Option<String>, ApiError> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) if text.trim().is_empty() => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        _ => Err(invalid("this field must be a string", param)),
    }
}

/// The texts of a list, without the empty ones.
fn texts(value: &Value, param: &'static str) -> Result<Vec<String>, ApiError> {
    let list = match value {
        Value::Null => return Ok(Vec::new()),
        Value::Array(list) => list,
        _ => return Err(invalid("this field must be a list of strings", param)),
    };
    list.iter()
        .filter_map(|entry| text(entry, param).transpose())
        .collect()
}

/// The `language`, or the one entry of `languages`.
fn language(asked: &Value) -> Result<Option<String>, ApiError> {
    let one = text(&asked["language"], LANGUAGE)?;
    let mut several = texts(&asked["languages"], LANGUAGES)?;
    match (one, several.len()) {
        (one, 0) => Ok(one),
        (None, 1) => Ok(several.pop()),
        (Some(_), _) => Err(invalid(
            "send `language` or `languages`, not both",
            LANGUAGES,
        )),
        (None, _) => Err(invalid(
            "`languages` may have one entry; leave it out for a model that finds the language",
            LANGUAGES,
        )),
    }
}

/// The `prompt` with the `keywords` after it, with a comma between two, as
/// a prompt of key terms is written.
fn prompt(asked: &Value) -> Result<Option<String>, ApiError> {
    let mut parts: Vec<String> = text(&asked["prompt"], PROMPT)?.into_iter().collect();
    parts.extend(texts(&asked["keywords"], KEYWORDS)?);
    Ok((!parts.is_empty()).then(|| parts.join(", ")))
}

/// The rate of `format`, which must be PCM.
pub(super) fn rate(format: &Value) -> Result<u32, ApiError> {
    if format.is_null() {
        return Ok(DEFAULT_RATE);
    }
    if !format["type"].is_null() && format["type"] != "audio/pcm" {
        return Err(ApiError::new(
            Code::UnsupportedFormat,
            "live audio must be `audio/pcm`: mono, 16 bits a sample, little-endian",
        )
        .with_param(FORMAT));
    }
    if format["rate"].is_null() {
        return Ok(DEFAULT_RATE);
    }
    format["rate"]
        .as_u64()
        .and_then(|rate| u32::try_from(rate).ok())
        .filter(|rate| RATES.contains(rate))
        .ok_or_else(|| {
            ApiError::new(
                Code::UnsupportedFormat,
                "the rate of live audio must be 8000, 16000, 24000 or 48000",
            )
            .with_param(RATE)
        })
}

/// Who ends a phrase: the client with an explicit `null`, and otherwise the
/// provider after a silence. When the client says nothing of it, a provider
/// that finds no pauses may leave the ends to the client: OpenAI's own
/// models without them do the same.
pub(super) fn turns(detection: Option<&Value>) -> Result<Turns, ApiError> {
    let detected = |silence| Turns::Detected {
        silence_ms: Some(silence),
        optional: false,
    };
    let detection = match detection {
        None => {
            return Ok(Turns::Detected {
                silence_ms: Some(DEFAULT_SILENCE),
                optional: true,
            });
        }
        Some(Value::Null) => return Ok(Turns::Committed),
        Some(detection) => detection,
    };
    if detection["type"] != "server_vad" {
        return Err(invalid(
            "`turn_detection` must be `null` or have the type `server_vad`",
            TURNS,
        ));
    }
    let silence = &detection["silence_duration_ms"];
    if silence.is_null() {
        return Ok(detected(DEFAULT_SILENCE));
    }
    silence
        .as_u64()
        .filter(|silence| (1..=MAX_SILENCE).contains(silence))
        .and_then(|silence| u32::try_from(silence).ok())
        .map(detected)
        .ok_or_else(|| {
            invalid(
                "`silence_duration_ms` must be a whole number from 1 to 10000",
                TURNS,
            )
        })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
