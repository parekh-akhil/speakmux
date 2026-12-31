use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;

use super::{
    AudioFormat, AudioInput, BilledCost, ErrorKind, KeyCheck, LengthOnly, ProviderError, Refusal,
    SpeechStream, Tokens,
};

/// The longest voice, in bytes, that `Debug` output repeats. A name is
/// shorter; what is longer is a cloned voice itself, which is personal data.
const LONGEST_NAME: usize = 256;

/// A request to synthesize speech. Its `Debug` output gives the lengths of
/// the text and of the instructions, not what they say, and only the length
/// of a voice too long to be a name.
#[derive(Clone, PartialEq)]
pub struct TtsRequest {
    /// The provider's own model identifier.
    pub model: String,
    /// The text to speak.
    pub input: String,
    /// The provider's own voice identifier.
    pub voice: String,
    /// A language code, for providers that need one. A provider that has no
    /// place for it is not sent it and says so in [`Speech::ignored`]; the
    /// request is not refused.
    pub language: Option<String>,
    /// The audio format to produce.
    pub format: AudioFormat,
    /// Speaking rate where 1.0 is normal, for providers that support it.
    pub speed: Option<f32>,
    /// How to speak the text (tone, pace, accent), in words, for providers
    /// that take such instructions. A provider that cannot use them is not
    /// sent them and says so in [`Speech::ignored`]; the request is not
    /// refused.
    pub instructions: Option<String>,
}

impl fmt::Debug for TtsRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let instructions = self.instructions.as_deref().map(LengthOnly);
        let length = LengthOnly(&self.voice);
        let voice: &dyn fmt::Debug = if self.voice.len() > LONGEST_NAME {
            &length
        } else {
            &self.voice
        };
        f.debug_struct("TtsRequest")
            .field("model", &self.model)
            .field("input", &LengthOnly(&self.input))
            .field("voice", voice)
            .field("language", &self.language)
            .field("format", &self.format)
            .field("speed", &self.speed)
            .field("instructions", &instructions)
            .finish()
    }
}

/// A field of a [`TtsRequest`] that a provider may be unable to use without
/// refusing the request for it: the speech then does not follow the field.
/// The fields are ordered as they are declared, which is the order a list of
/// them is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TtsField {
    /// [`TtsRequest::instructions`].
    Instructions,
    /// [`TtsRequest::language`].
    Language,
}

impl TtsField {
    /// The field's name, as a speech request writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Instructions => "instructions",
            Self::Language => "language",
        }
    }
}

/// Synthesized audio. Its `Debug` output gives the length of the audio, not
/// the audio.
#[derive(Clone, PartialEq, Eq)]
pub struct Speech {
    /// The encoded audio.
    pub audio: Bytes,
    /// How `audio` is encoded.
    pub format: AudioFormat,
    /// The fields of the request the provider was not sent because it
    /// cannot use them, each once and in the order of [`TtsField`]: the
    /// speech does not follow them. Empty
    /// when every field that was set was sent.
    pub ignored: Vec<TtsField>,
    /// The tokens the provider counted for the request, when it reports
    /// them; what a price per token is estimated from.
    pub tokens: Option<Tokens>,
    /// The ids the provider gave the calls that made the speech, when it
    /// gives them, in order: one for each piece of a text spoken in pieces.
    /// What its billed cost is read by ([`TtsProvider::billed_cost`]).
    pub provider_requests: Vec<String>,
}

impl fmt::Debug for Speech {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Speech")
            .field("audio", &format_args!("{} bytes", self.audio.len()))
            .field("format", &self.format)
            .field("ignored", &self.ignored)
            .field("tokens", &self.tokens)
            .field("provider_requests", &self.provider_requests.len())
            .finish()
    }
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

/// How a provider makes a voice from a recording of someone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cloning {
    /// The model that speaks with the voices it makes, and with no other.
    pub model: &'static str,
    /// The shortest recording it takes.
    pub shortest: Duration,
    /// The longest recording it takes.
    pub longest: Duration,
    /// The formats of a recording it takes.
    pub formats: &'static [AudioFormat],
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

    /// Synthesizes speech for one request and gives the audio as it is
    /// made.
    ///
    /// The default is for a provider that cannot do that: it waits for the
    /// whole answer of [`synthesize`](Self::synthesize) and gives it as one
    /// piece, with [`SpeechStream::as_made`] `false`.
    ///
    /// # Errors
    ///
    /// Returns a [`ProviderError`] as [`synthesize`](Self::synthesize) does,
    /// for everything the provider says before the first audio. What goes
    /// wrong later is an error of the [`SpeechStream::audio`].
    async fn stream(&self, request: TtsRequest) -> Result<SpeechStream, ProviderError> {
        self.synthesize(request).await.map(SpeechStream::from)
    }

    /// Lists the voices of one model.
    ///
    /// The list is empty when the provider has no voice list for the model:
    /// a model it does not know, or a server that names no voices at all.
    /// That is not an error.
    ///
    /// # Errors
    ///
    /// Returns a [`ProviderError`] when the lookup fails. A provider whose
    /// voices come from an API call fails when it rejects the request, cannot
    /// be reached, or returns a list the adapter cannot read. A provider may
    /// also refuse the call because it offers no voice list at all; the
    /// error's kind says which.
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError>;

    /// Checks the credential with a call that costs nothing, as
    /// [`SttProvider::check_key`](super::SttProvider::check_key) does.
    ///
    /// # Errors
    ///
    /// The [`ProviderError`] of the call.
    async fn check_key(&self) -> Option<Result<KeyCheck, ProviderError>> {
        None
    }

    /// What the provider billed for the call it numbered `request`, as
    /// [`SttProvider::billed_cost`](super::SttProvider::billed_cost) says.
    ///
    /// # Errors
    ///
    /// The [`ProviderError`] of the call.
    async fn billed_cost(&self, request: &str) -> Option<Result<BilledCost, ProviderError>> {
        let _ = request;
        None
    }

    /// How the provider makes a voice from a recording; `None` when it
    /// cannot, or its adapter does not.
    fn cloning(&self) -> Option<Cloning> {
        None
    }

    /// Makes a voice from `sample`, a recording of one person speaking, and
    /// gives what [`TtsRequest::voice`] must hold for the model of
    /// [`cloning`](Self::cloning) to speak with it. That is personal data:
    /// whoever has it can speak with the person's voice.
    ///
    /// The caller makes sure that the person agreed.
    ///
    /// # Errors
    ///
    /// The [`ProviderError`] of the call, and a refusal of kind
    /// `UnsupportedCapability` from a provider that makes no voices.
    async fn clone_voice(&self, sample: AudioInput) -> Result<String, ProviderError> {
        let _ = sample;
        Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::Other("this provider makes no voice from a recording"),
        ))
    }
}
