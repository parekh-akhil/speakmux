use std::fmt;

use async_trait::async_trait;

use super::{
    AudioInput, BilledCost, ErrorKind, KeyCheck, LengthOnly, LiveRequest, LiveSession,
    ProviderError, Refusal, Tokens, TranscriptStream,
};

/// How much timing detail a transcription should carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SttDetail {
    /// The text only.
    Text,
    /// The text and per-segment timings.
    Segments,
    /// The text and per-word timings.
    Words,
    /// The text, per-segment timings and per-word timings.
    WordsAndSegments,
}

impl SttDetail {
    /// Whether this detail asks for per-word timings.
    #[must_use]
    pub const fn words(self) -> bool {
        matches!(self, Self::Words | Self::WordsAndSegments)
    }
}

/// A request to transcribe one clip. Its `Debug` output gives the lengths of
/// the audio and of the prompt, not what they hold.
#[derive(Clone, PartialEq)]
pub struct SttRequest {
    /// The provider's own model identifier.
    pub model: String,
    /// The clip to transcribe.
    pub audio: AudioInput,
    /// A language code to force, or `None` to let the provider detect it.
    pub language: Option<String>,
    /// Text that biases the transcription, for providers that accept one.
    pub prompt: Option<String>,
    /// How much timing detail to return.
    pub detail: SttDetail,
}

impl fmt::Debug for SttRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SttRequest")
            .field("model", &self.model)
            .field("audio", &self.audio)
            .field("language", &self.language)
            .field("prompt", &self.prompt.as_deref().map(LengthOnly))
            .field("detail", &self.detail)
            .finish()
    }
}

/// A span of a transcript.
///
/// The start, the end and the text are always there. The other fields are
/// those of a Whisper segment, as the OpenAI API names them; each is what
/// the provider sent, and `None` when it sent none: an adapter never makes
/// one up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Segment {
    /// Start of the span, in seconds from the start of the clip.
    pub start: f64,
    /// End of the span, in seconds from the start of the clip.
    pub end: f64,
    /// The transcribed text of the span.
    pub text: String,
    /// Where the model's window over the clip started for this span.
    pub seek: Option<u64>,
    /// The ids of the model's tokens for the text of the span.
    pub tokens: Option<Vec<u64>>,
    /// The sampling temperature the span was decoded with.
    pub temperature: Option<f64>,
    /// The average log probability of the span's tokens.
    pub avg_logprob: Option<f64>,
    /// How much the span's text compresses, a sign of repetition.
    pub compression_ratio: Option<f64>,
    /// How likely the model held the span to hold no speech.
    pub no_speech_prob: Option<f64>,
}

/// A single word of a transcript.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    /// Start of the word, in seconds from the start of the clip.
    pub start: f64,
    /// End of the word, in seconds from the start of the clip.
    pub end: f64,
    /// The word as transcribed.
    pub word: String,
}

/// The result of transcribing one clip.
#[derive(Debug, Clone, PartialEq)]
pub struct Transcript {
    /// The full transcribed text.
    pub text: String,
    /// The language the provider detected or used, if it says.
    pub language: Option<String>,
    /// The clip length in seconds, if the provider reports it.
    pub duration_seconds: Option<f64>,
    /// Segment timings; empty unless requested and supported.
    pub segments: Vec<Segment>,
    /// Word timings; empty unless requested and supported.
    pub words: Vec<Word>,
    /// The provider's confidence score, if it returns one. Scores are not
    /// comparable across providers.
    pub confidence: Option<f32>,
    /// The tokens the provider counted for the request, when it reports
    /// them; what a price per token is estimated from.
    pub tokens: Option<Tokens>,
    /// The ids the provider gave the calls that made the transcript, when
    /// it gives them, in order; what its billed cost is read by
    /// ([`SttProvider::billed_cost`]). Empty for most providers.
    pub provider_requests: Vec<String>,
}

/// A speech-to-text adapter.
#[async_trait]
pub trait SttProvider: Send + Sync {
    /// Transcribes one clip.
    ///
    /// # Errors
    ///
    /// Returns a [`ProviderError`] when the provider rejects the request,
    /// cannot be reached, answers too slowly, or returns a response the adapter
    /// cannot read. The error's kind says which.
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError>;

    /// Transcribes one clip and gives the text as it is found.
    ///
    /// The default is for a provider that cannot do that: it waits for the
    /// whole answer of [`transcribe`](Self::transcribe) and gives its text at
    /// once, with [`TranscriptStream::as_made`] `false`.
    ///
    /// # Errors
    ///
    /// Returns a [`ProviderError`] as [`transcribe`](Self::transcribe) does,
    /// for everything the provider says before the first words. What goes
    /// wrong later is an error of the [`TranscriptStream::source`].
    async fn transcribe_stream(
        &self,
        request: SttRequest,
    ) -> Result<TranscriptStream, ProviderError> {
        self.transcribe(request).await.map(TranscriptStream::from)
    }

    /// Opens a session that transcribes speech while it is spoken. The
    /// default refuses it, for a provider that takes finished clips only.
    ///
    /// # Errors
    ///
    /// Returns an `UnsupportedCapability` error when the provider or the
    /// model has no live sessions, and otherwise a [`ProviderError`] as
    /// [`transcribe`](Self::transcribe) does.
    async fn live(&self, request: LiveRequest) -> Result<LiveSession, ProviderError> {
        let _ = request;
        Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::Other("this provider does not transcribe speech while it is spoken"),
        ))
    }

    /// Whether [`live`](Self::live) opens sessions at all; the manifest says
    /// for which models. An adapter that has them says so here, so that the
    /// web page offers only what can work.
    fn hears_live(&self) -> bool {
        false
    }

    /// Checks the credential with a call that costs nothing, such as a list
    /// of models: `None` when the provider has no such call, `Ok` when the
    /// provider accepted the credential, with the models it listed for it
    /// when it lists them.
    ///
    /// # Errors
    ///
    /// The [`ProviderError`] of the call: of kind `Auth` when the provider
    /// rejected the credential.
    async fn check_key(&self) -> Option<Result<KeyCheck, ProviderError>> {
        None
    }

    /// What the provider billed for the call it numbered `request`, one of
    /// a transcript's [`provider_requests`](Transcript::provider_requests):
    /// `None` when the provider has no such call. It is asked with the
    /// credential that made the call, and it costs nothing.
    ///
    /// # Errors
    ///
    /// The [`ProviderError`] of the call: of kind `Auth` when the credential
    /// may not read what was billed.
    async fn billed_cost(&self, request: &str) -> Option<Result<BilledCost, ProviderError>> {
        let _ = request;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::SttDetail;

    #[test]
    fn only_the_details_with_words_ask_for_words() {
        let asked = [
            SttDetail::Text,
            SttDetail::Segments,
            SttDetail::Words,
            SttDetail::WordsAndSegments,
        ]
        .map(SttDetail::words);

        assert_eq!(asked, [false, false, true, true]);
    }
}
