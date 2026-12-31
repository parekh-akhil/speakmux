//! A voice made from a recording, through
//! `POST <base URL>/api/v1/tts/voice-clone/embeddings`.
//!
//! Gnani keeps no voice under a name. It answers with an embedding, a list of
//! numbers written as text, that describes how the person sounds, and wants it
//! back with every request for speech. The fields and limits are those of
//! <https://docs.gnani.ai/api/VC/voice-clone-embeddings>, read on 2026-12-31.

use std::time::Duration;

use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};
use speakmux_core::speech::{AudioFormat, AudioInput, Cloning, ErrorKind, ProviderError, Refusal};

use super::error::invalid_response;
use super::voices::CLONED;
use super::{Answer, Gnani};

/// What Gnani takes: WAV or MP3 of one person, from 5 to 30 seconds.
pub(super) const CLONING: Cloning = Cloning {
    model: CLONED,
    shortest: Duration::from_secs(5),
    longest: Duration::from_secs(30),
    formats: &[AudioFormat::Wav, AudioFormat::Mp3],
};

/// The longest embedding taken, in bytes. Gnani's holds 768 numbers of two
/// bytes, about 2 KB as text; the rest is room for a larger one.
const LONGEST: usize = 64 * 1024;

/// The embedding of a voice, with the fields Gnani wants back. It is personal
/// data, so there is no `Debug` output of it.
#[derive(Deserialize, Serialize)]
pub(super) struct Print {
    embedding: String,
    shape: Vec<u32>,
    dtype: String,
}

impl Print {
    /// The embedding that `voice`, the voice of a request, holds.
    ///
    /// # Errors
    ///
    /// A refusal, as for a voice the model does not have, when it holds none.
    pub(super) fn read(voice: &str) -> Result<Self, ProviderError> {
        let print = serde_json::from_str(voice).ok().filter(Self::is_whole);
        print.ok_or_else(|| {
            ProviderError::refused(ErrorKind::UnsupportedCapability, Refusal::UnknownVoice)
        })
    }

    fn is_whole(&self) -> bool {
        (1..=LONGEST).contains(&self.embedding.len()) && !self.shape.is_empty()
    }
}

/// The answer to a recording, with only the fields the adapter reads.
#[derive(Deserialize)]
struct Made {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    voice_clone_embedding: Print,
}

impl Gnani {
    /// Sends `sample` as `audio_file` and gives the embedding of the answer
    /// as JSON text, which is what a request for speech names as its voice.
    ///
    /// # Errors
    ///
    /// An `UnsupportedFormat` refusal, before anything is sent, for a
    /// recording that is not WAV or MP3. The error for the status when Gnani
    /// rejects it: `Auth` also when the key may not clone voices.
    /// `InvalidResponse` when a successful answer has no embedding.
    pub(super) async fn make_voice(&self, sample: AudioInput) -> Result<String, ProviderError> {
        if !CLONING.formats.contains(&sample.format) {
            return Err(ProviderError::refused(
                ErrorKind::UnsupportedFormat,
                Refusal::Other("this provider makes a voice from WAV or MP3 only"),
            ));
        }
        let length = sample.bytes.len() as u64;
        let clip = Part::stream_with_length(sample.bytes, length)
            .file_name(format!("audio.{}", sample.format.extension()))
            .mime_str(sample.format.mime())
            .map_err(|_| {
                ProviderError::new(
                    ErrorKind::InvalidRequest,
                    "the recording's media type could not be set",
                )
            })?;
        let form = Form::new().part("audio_file", clip);
        let post = self.context.http.post(self.make_voice.clone());
        let answer = self.send(post.multipart(form)).await?;
        voice_of(&answer).ok_or_else(|| {
            invalid_response(
                answer.status,
                "the provider's answer holds no voice that can be read",
            )
        })
    }
}

/// The voice of a successful answer, as text; `None` when it has none.
fn voice_of(answer: &Answer) -> Option<String> {
    let made: Made = serde_json::from_slice(&answer.body).ok()?;
    let print = made.data.voice_clone_embedding;
    if !print.is_whole() {
        return None;
    }
    serde_json::to_string(&print).ok()
}
