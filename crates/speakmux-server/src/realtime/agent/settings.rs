//! The settings of a conversation: those of the agent, and what
//! `session.update` changes of them.

use std::fmt;

use serde_json::{Value, json};
use speakmux_core::config::{AgentConfig, MAX_INSTRUCTIONS_LENGTH};
use speakmux_core::speech::Turns;

use super::super::settings::{DEFAULT_RATE, DEFAULT_SILENCE, LANGUAGE, invalid, rate, text, turns};
use super::sound::RATE;
use crate::error::{ApiError, Code};

const SESSION: &str = "session";
const TYPE: &str = "session.type";
const TURNS: &str = "session.audio.input.turn_detection";
const OUTPUT: &str = "session.audio.output.format";
const VOICE: &str = "session.audio.output.voice";
const MODALITIES: &str = "session.output_modalities";
const TOOLS: &str = "session.tools";
const INSTRUCTIONS: &str = "session.instructions";

const FIXED: &str = "the format, the language and the pauses of the audio cannot be changed once \
                     audio was sent; open another session";

/// How a conversation goes.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Settings {
    /// What the app tells the language model, in place of what the owner
    /// does.
    pub(super) instructions: Option<String>,
    pub(super) voice: Option<String>,
    pub(super) input: Input,
    /// Whether the end of a phrase starts an answer.
    pub(super) answers: bool,
    /// Whether the person stops an answer by speaking.
    pub(super) interrupts: bool,
}

/// How the person is heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Input {
    pub(super) language: Option<String>,
    pub(super) rate: u32,
    /// The silence that ends a phrase; `None` leaves that to the client.
    pub(super) silence_ms: Option<u32>,
}

/// Shows no words of the app's.
impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Settings")
            .field("input", &self.input)
            .field("answers", &self.answers)
            .field("interrupts", &self.interrupts)
            .finish_non_exhaustive()
    }
}

impl Settings {
    /// Those of `agent`, until the client changes them.
    pub(super) fn of(agent: &AgentConfig) -> Self {
        Self {
            instructions: None,
            voice: agent.voice.clone(),
            input: Input {
                language: agent.language.clone(),
                rate: DEFAULT_RATE,
                silence_ms: Some(DEFAULT_SILENCE),
            },
            answers: true,
            interrupts: true,
        }
    }

    /// These settings with what `session`, the field of a `session.update`,
    /// changes. What it does not name stays, and a field this gateway does
    /// not know is skipped. `begun` once audio was sent.
    ///
    /// # Errors
    ///
    /// Returns an error that names the field at fault.
    pub(super) fn updated(&self, session: Option<&Value>, begun: bool) -> Result<Self, ApiError> {
        let session = session
            .filter(|session| session.is_object())
            .ok_or_else(|| invalid("`session` must be an object", SESSION))?;
        if !session["type"].is_null() && session["type"] != "realtime" {
            return Err(invalid(
                "`session.type` must be `realtime` in a session with a voice agent",
                TYPE,
            ));
        }
        not_offered(session)?;
        let mut new = self.clone();
        if session.get("instructions").is_some() {
            new.instructions = text(&session["instructions"], INSTRUCTIONS)?;
            check_length(new.instructions.as_deref())?;
        }
        let output = &session["audio"]["output"];
        if let Some(voice) = text(&output["voice"], VOICE)? {
            new.voice = Some(voice);
        }
        let input = &session["audio"]["input"];
        if !input["format"].is_null() {
            new.input.rate = rate(&input["format"])?;
        }
        if input["transcription"].get("language").is_some() {
            new.input.language = text(&input["transcription"]["language"], LANGUAGE)?;
        }
        if let Some(detection) = input.get("turn_detection") {
            new.input.silence_ms = match turns(Some(detection))? {
                Turns::Committed => None,
                Turns::Detected { silence_ms, .. } => silence_ms,
            };
            new.answers = switch(&detection["create_response"])?;
            new.interrupts = switch(&detection["interrupt_response"])?;
        }
        if begun && new.input != self.input {
            return Err(invalid(FIXED, "session.audio.input"));
        }
        Ok(new)
    }

    /// The settings as an event says them. What the owner tells the language
    /// model is not among them.
    pub(super) fn shown(&self) -> Value {
        json!({
            "output_modalities": ["audio"],
            "instructions": self.instructions,
            "tools": [],
            "audio": {
                "input": {
                    "format": { "type": "audio/pcm", "rate": self.input.rate },
                    "transcription": { "language": self.input.language },
                    "turn_detection": self.input.silence_ms.map(|silence_ms| json!({
                        "type": "server_vad",
                        "silence_duration_ms": silence_ms,
                        "create_response": self.answers,
                        "interrupt_response": self.interrupts,
                    })),
                },
                "output": {
                    "format": { "type": "audio/pcm", "rate": RATE },
                    "voice": self.voice,
                },
            },
        })
    }
}

/// Refuses what an app would rely on and this gateway does not do.
fn not_offered(session: &Value) -> Result<(), ApiError> {
    let refuse =
        |message, param| Err(ApiError::new(Code::UnsupportedCapability, message).with_param(param));
    if session["tools"]
        .as_array()
        .is_some_and(|tools| !tools.is_empty())
    {
        return refuse("a voice agent of this gateway calls no tools yet", TOOLS);
    }
    let modalities = &session["output_modalities"];
    if !modalities.is_null() && *modalities != json!(["audio"]) {
        return refuse(
            "a voice agent answers with audio, which comes with its text: `output_modalities` \
             must be `[\"audio\"]`",
            MODALITIES,
        );
    }
    let format = &session["audio"]["output"]["format"];
    let pcm = format["type"].is_null() || format["type"] == "audio/pcm";
    let known = format["rate"].is_null() || format["rate"] == RATE;
    if !(pcm && known) {
        return Err(ApiError::new(
            Code::UnsupportedFormat,
            "a voice agent speaks as `audio/pcm` at 24000: mono, 16 bits a sample, little-endian",
        )
        .with_param(OUTPUT));
    }
    Ok(())
}

/// Refuses `instructions` that are too long.
pub(super) fn check_length(instructions: Option<&str>) -> Result<(), ApiError> {
    if instructions.is_some_and(|text| text.chars().count() > MAX_INSTRUCTIONS_LENGTH) {
        return Err(ApiError::new(
            Code::InputTooLarge,
            "`instructions` may have at most 16000 characters",
        )
        .with_param(INSTRUCTIONS));
    }
    Ok(())
}

/// `true` unless `value` is `false`.
fn switch(value: &Value) -> Result<bool, ApiError> {
    match value {
        Value::Null => Ok(true),
        Value::Bool(on) => Ok(*on),
        _ => Err(invalid(
            "`create_response` and `interrupt_response` must be `true` or `false`",
            TURNS,
        )),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use speakmux_core::config::load;

    use super::*;

    fn agent() -> Settings {
        let config = load(
            "[providers.p]\nkind = \"groq\"\ncredentials = [\"env:K\"]\n\
             [agents.a]\nlisten = \"p/m\"\nspeak = \"p/m\"\nvoice = \"troy\"\nlanguage = \"hi\"\n\
             llm = { base_url = \"http://localhost/v1\", model = \"m\" }\n",
            "config.toml",
        )
        .unwrap();
        Settings::of(&config.agents["a"])
    }

    fn code(session: &Value, begun: bool) -> &'static str {
        let refused = agent().updated(Some(session), begun);
        refused.unwrap_err().code().as_str()
    }

    #[test]
    fn what_is_not_named_stays() {
        let before = agent();
        let after = before
            .updated(Some(&json!({ "type": "realtime", "zq": 1 })), true)
            .unwrap();
        assert!(before == after);

        let new = json!({
            "instructions": "Be kind.",
            "audio": {
                "input": {
                    "format": { "type": "audio/pcm", "rate": 16_000 },
                    "transcription": { "language": null },
                    "turn_detection": {
                        "type": "server_vad",
                        "silence_duration_ms": 300,
                        "interrupt_response": false,
                    },
                },
                "output": { "voice": "tara", "format": { "type": "audio/pcm", "rate": 24_000 } },
            },
        });
        let after = before.updated(Some(&new), false).unwrap();
        assert_eq!(after.instructions.as_deref(), Some("Be kind."));
        assert_eq!(after.voice.as_deref(), Some("tara"));
        let input = Input {
            language: None,
            rate: 16_000,
            silence_ms: Some(300),
        };
        assert_eq!(after.input, input);
        assert!(after.answers && !after.interrupts);
        assert_eq!(after.shown()["audio"]["input"]["format"]["rate"], 16_000);
    }

    #[test]
    fn the_client_may_say_where_a_phrase_ends() {
        let push = json!({ "audio": { "input": { "turn_detection": null } } });
        let after = agent().updated(Some(&push), false).unwrap();
        assert_eq!(after.input.silence_ms, None);
        assert!(after.shown()["audio"]["input"]["turn_detection"].is_null());
        assert_eq!(code(&push, true), "invalid_request", "audio was sent");
    }

    #[test]
    fn what_this_gateway_does_not_do_is_refused() {
        for (session, refused) in [
            (json!({ "type": "transcription" }), "invalid_request"),
            (json!({ "instructions": 7 }), "invalid_request"),
            (
                json!({ "instructions": "x".repeat(16_001) }),
                "input_too_large",
            ),
            (json!({ "tools": [{}] }), "unsupported_capability"),
            (
                json!({ "output_modalities": ["text"] }),
                "unsupported_capability",
            ),
            (
                json!({ "audio": { "output": { "format": { "type": "audio/pcmu" } } } }),
                "unsupported_format",
            ),
            (
                json!({ "audio": { "input": { "turn_detection": {
                    "type": "server_vad", "create_response": 1,
                } } } }),
                "invalid_request",
            ),
        ] {
            assert_eq!(code(&session, false), refused, "{session}");
        }
        assert!(agent().updated(None, false).is_err());
    }
}
