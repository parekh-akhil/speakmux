use crate::speech::{AudioFormat, AudioInput, SttDetail, SttRequest, TtsRequest};

/// The prompt [`SttCase::new`] sets.
pub const DEFAULT_PROMPT: &str = "A short greeting.";

/// The speaking rate [`TtsCase::new`] sets. It is not 1.0, so a request that
/// carries it can be told from one that carries the provider's default.
pub const DEFAULT_SPEED: f32 = 1.25;

/// The PCM sample rate [`TtsCase::new`] sets, in Hz: the one the format name
/// `pcm` stands for.
pub const DEFAULT_PCM_SAMPLE_RATE: u32 = 24_000;

/// The names the OpenAI audio API gives the three request fields the checks
/// look for. A new case expects them.
const LANGUAGE_FIELD: &str = "language";
const PROMPT_FIELD: &str = "prompt";
const SPEED_FIELD: &str = "speed";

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
    /// The request field that must hold the language, as
    /// [`SeenRequest::fields`](super::SeenRequest::fields) names it. `None`
    /// accepts the language in any field.
    pub language_field: Option<String>,
    /// The request field that must hold the prompt. `None` accepts the prompt
    /// in any field.
    pub prompt_field: Option<String>,
}

impl SttCase {
    /// A case for `model` with a clip spoken in `language`, and
    /// [`DEFAULT_PROMPT`] as the prompt.
    ///
    /// The language is expected in the request field `language` and the
    /// prompt in `prompt`, the names of the OpenAI audio API. For a vendor
    /// that names them differently, set
    /// [`language_field`](Self::language_field) and
    /// [`prompt_field`](Self::prompt_field).
    pub fn new(model: impl Into<String>, audio: AudioInput, language: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            audio,
            language: language.into(),
            prompt: DEFAULT_PROMPT.to_owned(),
            language_field: Some(LANGUAGE_FIELD.to_owned()),
            prompt_field: Some(PROMPT_FIELD.to_owned()),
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
    /// The request field that must hold the speed, as
    /// [`SeenRequest::fields`](super::SeenRequest::fields) names it. `None`
    /// accepts the speed in any field.
    pub speed_field: Option<String>,
    /// The sample rate, in Hz, of the 16-bit PCM the `tts.format_pcm` checks
    /// ask for. Set it to the provider's own rate when that is not
    /// [`DEFAULT_PCM_SAMPLE_RATE`]: a provider with PCM at one rate refuses a
    /// request for another.
    pub pcm_sample_rate: u32,
}

impl TtsCase {
    /// A case for `model` that speaks `input` with `voice` in `format`, with
    /// [`DEFAULT_SPEED`] as the speed and [`DEFAULT_PCM_SAMPLE_RATE`] as the
    /// PCM sample rate.
    ///
    /// The speed is expected in the request field `speed`, the name of the
    /// OpenAI audio API. For a vendor that names it differently, set
    /// [`speed_field`](Self::speed_field).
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
            speed_field: Some(SPEED_FIELD.to_owned()),
            pcm_sample_rate: DEFAULT_PCM_SAMPLE_RATE,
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
            instructions: None,
        }
    }

    /// The format the `tts.format_pcm` checks ask for: 16-bit PCM at
    /// [`pcm_sample_rate`](Self::pcm_sample_rate).
    pub fn pcm(&self) -> AudioFormat {
        AudioFormat::Pcm16 {
            sample_rate: self.pcm_sample_rate,
        }
    }
}
