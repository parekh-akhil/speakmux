use crate::speech::{AudioFormat, AudioInput, SttDetail, SttRequest, TtsRequest};

/// The prompt [`SttCase::new`] sets.
pub const DEFAULT_PROMPT: &str = "A short greeting.";

/// The speaking rate [`TtsCase::new`] sets. It is not 1.0, so a request that
/// carries it can be told from one that carries the provider's default.
pub const DEFAULT_SPEED: f32 = 1.25;

/// What the speech-to-text checks send: one model and one clip.
///
/// The same case serves the replayed conformance tests and a provider's live
/// tests, so both exercise the same request.
#[derive(Debug, Clone, PartialEq)]
pub struct SttCase {
    /// The provider's model identifier.
    pub model: String,
    /// The clip to transcribe.
    pub audio: AudioInput,
    /// The language spoken in the clip, sent by the `stt.language_hint` check.
    pub language: String,
    /// The prompt sent by the `stt.prompt` check.
    pub prompt: String,
}

impl SttCase {
    /// A case for `model` with a clip spoken in `language`, and
    /// [`DEFAULT_PROMPT`] as the prompt.
    pub fn new(model: impl Into<String>, audio: AudioInput, language: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            audio,
            language: language.into(),
            prompt: DEFAULT_PROMPT.to_owned(),
        }
    }

    /// The plain request for this case: the model and the clip, with no
    /// language, no prompt and text-only detail.
    pub fn request(&self) -> SttRequest {
        SttRequest {
            model: self.model.clone(),
            audio: self.audio.clone(),
            language: None,
            prompt: None,
            detail: SttDetail::Text,
        }
    }
}

/// What the text-to-speech checks send: one model, one voice and one text.
///
/// The same case serves the replayed conformance tests and a provider's live
/// tests, so both exercise the same request.
#[derive(Debug, Clone, PartialEq)]
pub struct TtsCase {
    /// The provider's model identifier.
    pub model: String,
    /// The provider's voice identifier.
    pub voice: String,
    /// The text to speak.
    pub input: String,
    /// The format the checks ask for when the capability is not about a
    /// format: one the model is known to produce.
    pub format: AudioFormat,
    /// The speaking rate sent by the `tts.speed` check.
    pub speed: f32,
}

impl TtsCase {
    /// A case for `model` that speaks `input` with `voice` in `format`, and
    /// [`DEFAULT_SPEED`] as the speed.
    pub fn new(
        model: impl Into<String>,
        voice: impl Into<String>,
        input: impl Into<String>,
        format: AudioFormat,
    ) -> Self {
        Self {
            model: model.into(),
            voice: voice.into(),
            input: input.into(),
            format,
            speed: DEFAULT_SPEED,
        }
    }

    /// The plain request for this case: the model, the voice and the text in
    /// the case's format, with no language and no speed.
    pub fn request(&self) -> TtsRequest {
        TtsRequest {
            model: self.model.clone(),
            input: self.input.clone(),
            voice: self.voice.clone(),
            language: None,
            format: self.format,
            speed: None,
        }
    }
}
