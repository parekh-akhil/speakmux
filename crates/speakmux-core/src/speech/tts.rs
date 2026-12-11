use async_trait::async_trait;
use bytes::Bytes;

use super::{AudioFormat, ProviderError};

/// A request to synthesize speech.
#[derive(Debug, Clone, PartialEq)]
pub struct TtsRequest {
    /// The provider's own model identifier.
    pub model: String,
    /// The text to speak.
    pub input: String,
    /// The provider's own voice identifier.
    pub voice: String,
    /// A language code, for providers that need one.
    pub language: Option<String>,
    /// The audio format to produce.
    pub format: AudioFormat,
    /// Speaking rate where 1.0 is normal, for providers that support it.
    pub speed: Option<f32>,
}

/// Synthesized audio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Speech {
    /// The encoded audio.
    pub audio: Bytes,
    /// How `audio` is encoded.
    pub format: AudioFormat,
}

/// A voice a text-to-speech model offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    /// The identifier to pass as [`TtsRequest::voice`].
    pub id: String,
    /// A human-readable name.
    pub name: String,
    /// Language codes the voice speaks; empty when the provider does not say.
    pub languages: Vec<String>,
}

/// A text-to-speech adapter.
#[async_trait]
pub trait TtsProvider: Send + Sync {
    /// Synthesizes speech for one request.
    ///
    /// # Errors
    ///
    /// Returns a [`ProviderError`] when the provider rejects the request,
    /// cannot be reached, answers too slowly, or returns audio the adapter
    /// cannot read. The error's kind says which.
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError>;

    /// Lists the voices of one model.
    ///
    /// # Errors
    ///
    /// Returns a [`ProviderError`] when the provider has no voice list for the
    /// model, rejects the request, cannot be reached, or returns a list the
    /// adapter cannot read.
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError>;
}
