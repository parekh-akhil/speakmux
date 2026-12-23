//! Speech as it is made: audio that arrives in pieces.

use std::fmt;

use async_trait::async_trait;
use bytes::Bytes;

use super::{AudioFormat, ProviderError, Speech, Tokens, TtsField};

/// The audio of one call to a provider, as it is made. Dropping it ends the
/// call.
#[async_trait]
pub trait AudioSource: Send {
    /// The next piece of the audio, or `None` once it is complete. A piece
    /// may be empty, and may end anywhere, also inside a sample.
    ///
    /// The future may be dropped before it is done only when the source is
    /// dropped too.
    ///
    /// # Errors
    ///
    /// Returns a [`ProviderError`] when the provider reports an error, the
    /// connection ends before the audio does, or a piece cannot be read.
    /// Nothing follows an error.
    async fn next(&mut self) -> Result<Option<Bytes>, ProviderError>;

    /// The tokens the provider counted, when it reports them: known once
    /// [`next`](Self::next) has given `None`.
    fn tokens(&self) -> Option<Tokens> {
        None
    }
}

/// Speech a provider has begun to answer with. Its `Debug` output holds
/// nothing of the audio.
pub struct SpeechStream {
    /// How the audio is encoded.
    pub format: AudioFormat,
    /// The fields of the request the provider was not sent, as
    /// [`Speech::ignored`] says.
    pub ignored: Vec<TtsField>,
    /// The ids the provider gave the call, as
    /// [`Speech::provider_requests`] says.
    pub provider_requests: Vec<String>,
    /// Whether the provider sends the audio while it makes it. `false` for
    /// an answer that was complete before it was given here.
    pub as_made: bool,
    /// The audio.
    pub audio: Box<dyn AudioSource>,
}

impl fmt::Debug for SpeechStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpeechStream")
            .field("format", &self.format)
            .field("ignored", &self.ignored)
            .field("provider_requests", &self.provider_requests.len())
            .field("as_made", &self.as_made)
            .finish_non_exhaustive()
    }
}

/// A whole answer, given as one piece.
impl From<Speech> for SpeechStream {
    fn from(speech: Speech) -> Self {
        Self {
            format: speech.format,
            ignored: speech.ignored,
            provider_requests: speech.provider_requests,
            as_made: false,
            audio: Box::new(Complete {
                audio: Some(speech.audio),
                tokens: speech.tokens,
            }),
        }
    }
}

/// Audio that is all there.
struct Complete {
    audio: Option<Bytes>,
    tokens: Option<Tokens>,
}

#[async_trait]
impl AudioSource for Complete {
    async fn next(&mut self) -> Result<Option<Bytes>, ProviderError> {
        Ok(self.audio.take())
    }

    fn tokens(&self) -> Option<Tokens> {
        self.tokens
    }
}
