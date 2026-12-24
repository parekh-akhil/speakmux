//! Reads the events of `POST <base URL>/api/v1/tts/sse`.
//!
//! The events are those of <https://docs.gnani.ai/api/TTS/tts-sse>, read on
//! 2026-12-24: `start`; `chunk`, with the base64 of the audio in `audio`;
//! `complete`, with `is_final` true and no audio; and `error`, whose fields
//! the page does not give, so it is read as an error body is.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use serde::Deserialize;
use speakmux_core::speech::{Credential, ProviderError};

use super::error;
use crate::spoken::{EventReader, Heard, invalid};
use crate::sse::Event;

/// The data of a `chunk` or a `complete`.
#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    audio: Option<String>,
    #[serde(default)]
    is_final: bool,
}

/// Reads Gnani's events. It holds the key, to take it out of an error.
pub(super) struct Chunks {
    pub(super) credential: Credential,
}

impl EventReader for Chunks {
    fn read(&mut self, event: &Event) -> Result<Heard, ProviderError> {
        let complete = event.name == "complete";
        if event.name == "error" {
            return Err(error::from_event(
                event.data.as_bytes(),
                self.credential.expose(),
            ));
        }
        if !complete && event.name != "chunk" {
            return Ok(Heard::default());
        }
        let chunk: Chunk = serde_json::from_str(&event.data)
            .map_err(|_| invalid("the provider sent a piece of speech that cannot be read"))?;
        let audio = STANDARD
            .decode(chunk.audio.unwrap_or_default())
            .map_err(|_| invalid("the provider sent speech that is not base64"))?;
        Ok(Heard {
            audio: Bytes::from(audio),
            complete: complete || chunk.is_final,
        })
    }
}
