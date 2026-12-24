//! Reads the events of a speech request with `"stream": true`.
//!
//! The events are those of
//! <https://ai.google.dev/gemini-api/docs/interactions/streaming> and the
//! reference (<https://ai.google.dev/api/interactions-api>), read on
//! 2026-12-24. The data of each is an object with its `event_type`:
//! `step.delta` holds a piece of what the model makes, and a `delta` of the
//! type `audio` the base64 of a piece of speech; `interaction.completed`
//! holds the interaction without its steps, with its `usage`; `error` holds
//! what went wrong. Google may add events and asks that one a client does
//! not know be passed over.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use serde::Deserialize;
use serde_json::Value;
use speakmux_core::speech::{Credential, ErrorKind, ProviderError, Tokens};

use super::error;
use super::interaction::{Borrowed, COMPLETED, Usage, Way};
use super::tts::AUDIO;
use crate::spoken::{EventReader, Heard, invalid};
use crate::sse::Event;

/// The data of the event `done`, which is no JSON.
const DONE: &str = "[DONE]";

/// What every event says of itself.
#[derive(Deserialize)]
struct Named<'a> {
    #[serde(borrow, default)]
    event_type: Option<Borrowed<'a>>,
}

/// The data of `step.delta`.
#[derive(Deserialize)]
struct Step<'a> {
    #[serde(borrow)]
    delta: Delta<'a>,
}

/// The data of `interaction.completed`.
#[derive(Deserialize)]
struct Completed<'a> {
    #[serde(borrow)]
    interaction: Ended<'a>,
}

/// A piece of what the model makes.
#[derive(Deserialize)]
struct Delta<'a> {
    #[serde(rename = "type", borrow, default)]
    kind: Option<Borrowed<'a>>,
    #[serde(borrow, default)]
    data: Option<Borrowed<'a>>,
    #[serde(default)]
    sample_rate: Option<u32>,
}

/// The interaction of the last event.
#[derive(Deserialize)]
struct Ended<'a> {
    #[serde(borrow, default)]
    status: Option<Borrowed<'a>>,
    #[serde(default)]
    usage: Option<Usage>,
}

/// Reads Gemini's events. It holds the key, to take it out of an error.
pub(super) struct Deltas {
    pub(super) credential: Credential,
    /// The rate the audio was asked for at, in Hz.
    pub(super) sample_rate: u32,
    pub(super) tokens: Option<Tokens>,
}

/// `data`, the data of an event, as a `T`.
fn read<'a, T: Deserialize<'a>>(data: &'a str) -> Result<T, ProviderError> {
    serde_json::from_str(data)
        .map_err(|_| invalid("the provider sent an event that cannot be read"))
}

/// Whether the delta in `data` names a type other than `audio`.
fn is_of_another_type(data: &str) -> bool {
    let step: Value = serde_json::from_str(data).unwrap_or_default();
    let kind = step.pointer("/delta/type").and_then(Value::as_str);
    kind.is_some_and(|kind| kind != AUDIO)
}

impl EventReader for Deltas {
    fn read(&mut self, event: &Event) -> Result<Heard, ProviderError> {
        if event.data == DONE {
            return Ok(Heard::default());
        }
        let named: Named<'_> = read(&event.data)?;
        let kind = named
            .event_type
            .as_ref()
            .map_or(event.name.as_str(), Borrowed::as_str);
        match kind {
            "step.delta" => self.piece(&event.data),
            "interaction.completed" => self.end(&read::<Completed<'_>>(&event.data)?.interaction),
            "error" => {
                let body: Value = read(&event.data)?;
                Err(error::from_event(&body, self.credential.expose()))
            }
            _ => Ok(Heard::default()),
        }
    }

    fn tokens(&self) -> Option<Tokens> {
        self.tokens
    }
}

impl Deltas {
    /// The audio of the delta in `data`, none for a delta of another type.
    fn piece(&self, data: &str) -> Result<Heard, ProviderError> {
        let delta = match read::<Step<'_>>(data) {
            Ok(step) => step.delta,
            // Another type may give its fields another form.
            Err(_) if is_of_another_type(data) => return Ok(Heard::default()),
            Err(error) => return Err(error),
        };
        if delta.kind.as_ref().map(Borrowed::as_str) != Some(AUDIO) {
            return Ok(Heard::default());
        }
        if delta
            .sample_rate
            .is_some_and(|rate| rate != self.sample_rate)
        {
            return Err(invalid(
                "the provider sent speech at another sample rate than the one asked for",
            ));
        }
        let data = delta.data.as_ref().map_or("", Borrowed::as_str);
        let audio = STANDARD
            .decode(data)
            .map_err(|_| invalid("the provider sent speech that is not base64"))?;
        Ok(Heard {
            audio: Bytes::from(audio),
            complete: false,
        })
    }

    /// Takes the tokens of the interaction that ended.
    fn end(&mut self, ended: &Ended<'_>) -> Result<Heard, ProviderError> {
        if ended.status.as_ref().map(Borrowed::as_str) != Some(COMPLETED) {
            return Err(ProviderError::new(
                ErrorKind::Upstream,
                "the provider did not complete the request",
            ));
        }
        self.tokens = ended.usage.as_ref().map(|usage| usage.tokens(Way::Speech));
        Ok(Heard {
            audio: Bytes::new(),
            complete: true,
        })
    }
}
