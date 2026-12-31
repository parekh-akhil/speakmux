//! One speech model, opened from its files and run.
//!
//! What the library does badly on its own is put right here, once:
//!
//! - It writes a Whisper transcript of at most six tokens a second and drops
//!   the rest. Hindi and Gujarati need more, so the limit is raised
//!   ([`TOKENS_PER_SECOND`]). A transcript that reaches even that limit is one
//!   in which the model repeats itself, and is an error.
//! - It panics on a text with a NUL character. Such a text is refused.
//! - It reads the first 30 seconds of a clip with Whisper and drops the rest,
//!   writes nonsense for a long clip with Omnilingual, and makes more mistakes
//!   in one with Parakeet. A longer clip than [`Recognizer::longest_seconds`]
//!   is refused; the caller splits it.
//!
//! What cannot be put right here: the library is C++, and some of its errors
//! end the whole program, for example a damaged list of tokens. A gateway must
//! not end with it, so it runs a model in a process of its own.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sherpa_onnx::{
    GenerationConfig, OfflineModelConfig, OfflineOmnilingualAsrCtcModelConfig, OfflineRecognizer,
    OfflineRecognizerConfig, OfflineTransducerModelConfig, OfflineTts, OfflineTtsConfig,
    OfflineTtsModelConfig, OfflineTtsSupertonicModelConfig, OfflineWhisperModelConfig,
};
use thiserror::Error;

pub use crate::clip::SAMPLE_RATE;

/// The most tokens a second Whisper may write. Hindi was measured at up to
/// nine; a model that repeats itself writes until it is stopped.
pub const TOKENS_PER_SECOND: u32 = 25;

/// The most tokens Whisper can write for one clip: its context of 448, less
/// the four it starts with and the one that ends it.
const WHISPER_TOKENS: usize = 443;

/// The steps Supertonic takes for each piece of speech, the number its makers
/// use. More are slower and no better to the ear, by their account.
const SUPERTONIC_STEPS: i32 = 8;

/// Why a model could not be opened or run. No message holds what was said or
/// what was to be spoken.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EngineError {
    /// A file of the model is missing.
    #[error("the model has no file `{0}`")]
    FileMissing(PathBuf),
    /// The path of a file cannot be given to the library.
    #[error("the path of the model is not valid Unicode: `{0}`")]
    PathNotUnicode(PathBuf),
    /// The library could not read the files: they are damaged, or belong to
    /// another kind of model. It does not always say so; see the module.
    #[error("the model could not be opened; its files may be damaged")]
    NotOpened,
    /// The clip is longer than the model reads.
    #[error("the clip is longer than the {0} seconds this model reads at a time")]
    ClipTooLong(u32),
    /// The library ran the clip and gave no result.
    #[error("the model gave no result")]
    NoResult,
    /// The model wrote until it was stopped, which it does when it repeats
    /// itself.
    #[error("the model repeated itself, so its transcript is not usable")]
    RepeatedItself,
    /// The text has a character that cannot be passed on.
    #[error("the text has a NUL character")]
    NulInText,
    /// The model has no voice of that number.
    #[error("the model has no voice {0}")]
    NoSuchVoice(u32),
    /// The library spoke the text and gave no sound.
    #[error("the model gave no sound")]
    NoSound,
}

/// The files of a speech to text model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecognizerFiles {
    /// A Whisper model.
    Whisper {
        /// The encoder, an ONNX file.
        encoder: PathBuf,
        /// The decoder, an ONNX file.
        decoder: PathBuf,
        /// The list of tokens.
        tokens: PathBuf,
    },
    /// An Omnilingual CTC model of Meta.
    Omnilingual {
        /// The model, an ONNX file.
        model: PathBuf,
        /// The list of tokens.
        tokens: PathBuf,
    },
    /// A Parakeet TDT model of NVIDIA, or one made from it.
    Parakeet {
        /// The encoder, an ONNX file. Its weights are in a file next to it,
        /// which it names itself.
        encoder: PathBuf,
        /// The decoder, an ONNX file.
        decoder: PathBuf,
        /// The joiner, an ONNX file.
        joiner: PathBuf,
        /// The list of tokens.
        tokens: PathBuf,
    },
}

/// The files of a text to speech model: the seven of Supertonic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthesizerFiles {
    /// Says how long the speech will be.
    pub duration_predictor: PathBuf,
    /// Reads the text.
    pub text_encoder: PathBuf,
    /// Makes the speech in its short form.
    pub vector_estimator: PathBuf,
    /// Turns the short form into sound.
    pub vocoder: PathBuf,
    /// The model's own settings, a JSON file.
    pub settings: PathBuf,
    /// The number of each character.
    pub characters: PathBuf,
    /// The voices.
    pub voices: PathBuf,
}

/// What a model heard in a clip.
#[derive(Clone, PartialEq, Eq)]
pub struct Heard {
    /// The words.
    pub text: String,
    /// The language, as Whisper names it (`hi`). The others do not say.
    pub language: Option<String>,
}

impl std::fmt::Debug for Heard {
    /// Says how long the text is and not what it is.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Heard")
            .field("text", &format_args!("{} bytes", self.text.len()))
            .field("language", &self.language)
            .finish()
    }
}

/// Speech, as samples between -1 and 1.
#[derive(Clone, PartialEq)]
pub struct Spoken {
    /// The samples, of one channel.
    pub samples: Vec<f32>,
    /// How many of them make a second.
    pub sample_rate: u32,
}

impl std::fmt::Debug for Spoken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spoken")
            .field("samples", &self.samples.len())
            .field("sample_rate", &self.sample_rate)
            .finish()
    }
}

/// An open speech to text model. It may be shared between threads.
pub struct Recognizer {
    inner: OfflineRecognizer,
    is_whisper: bool,
    longest_seconds: u32,
}

impl Recognizer {
    /// Opens the model of `files`, to run on `threads` threads. It reads the
    /// whole model into memory, which takes seconds for a large one.
    ///
    /// # Errors
    ///
    /// [`EngineError::FileMissing`], [`EngineError::PathNotUnicode`], or
    /// [`EngineError::NotOpened`] when the library cannot use the files.
    pub fn open(files: &RecognizerFiles, threads: u16) -> Result<Self, EngineError> {
        let mut model = OfflineModelConfig {
            num_threads: i32::from(threads.max(1)),
            ..OfflineModelConfig::default()
        };
        // Whisper's window is 30 seconds. Omnilingual's makers accept clips
        // under 40. Parakeet takes more and writes a long clip down worse: 20
        // is what those who packed it advise.
        let longest_seconds = match files {
            RecognizerFiles::Whisper {
                encoder,
                decoder,
                tokens,
            } => {
                model.whisper = OfflineWhisperModelConfig {
                    encoder: Some(file(encoder)?),
                    decoder: Some(file(decoder)?),
                    ..OfflineWhisperModelConfig::default()
                };
                model.tokens = Some(file(tokens)?);
                30
            }
            RecognizerFiles::Omnilingual {
                model: onnx,
                tokens,
            } => {
                model.omnilingual = OfflineOmnilingualAsrCtcModelConfig {
                    model: Some(file(onnx)?),
                };
                model.tokens = Some(file(tokens)?);
                40
            }
            RecognizerFiles::Parakeet {
                encoder,
                decoder,
                joiner,
                tokens,
            } => {
                model.transducer = OfflineTransducerModelConfig {
                    encoder: Some(file(encoder)?),
                    decoder: Some(file(decoder)?),
                    joiner: Some(file(joiner)?),
                };
                model.model_type = Some("nemo_transducer".to_owned());
                model.tokens = Some(file(tokens)?);
                20
            }
        };
        let config = OfflineRecognizerConfig {
            model_config: model,
            ..OfflineRecognizerConfig::default()
        };
        Ok(Self {
            inner: OfflineRecognizer::create(&config).ok_or(EngineError::NotOpened)?,
            is_whisper: matches!(files, RecognizerFiles::Whisper { .. }),
            longest_seconds,
        })
    }

    /// The longest clip the model is given at a time, in seconds.
    #[must_use]
    pub fn longest_seconds(&self) -> u32 {
        self.longest_seconds
    }

    /// Writes down a clip of one channel at [`SAMPLE_RATE`].
    ///
    /// `language` is a bare code such as `hi`. Whisper finds the language
    /// itself without one; Omnilingual and Parakeet always do, and ignore it.
    ///
    /// # Errors
    ///
    /// [`EngineError::ClipTooLong`], [`EngineError::RepeatedItself`],
    /// [`EngineError::NulInText`] for a language with such a character, and
    /// [`EngineError::NoResult`] when the library gives none.
    pub fn transcribe(
        &self,
        samples: &[f32],
        language: Option<&str>,
    ) -> Result<Heard, EngineError> {
        let rate = SAMPLE_RATE as usize;
        if samples.len() > self.longest_seconds() as usize * rate {
            return Err(EngineError::ClipTooLong(self.longest_seconds()));
        }
        let stream = self.inner.create_stream();
        if self.is_whisper {
            let language = language.unwrap_or_default();
            no_nul(language)?;
            stream.set_option("language", language);
            stream.set_option("max_tokens_per_second", &TOKENS_PER_SECOND.to_string());
            // As many as the model can write, not the half of it.
            stream.set_option("max_context_tokens", "-1");
        }
        // Silence follows a very short clip: the tokens are allowed by the
        // second, and the library ends the program over a clip of a moment. It
        // takes the samples of a stream once, so they are joined first.
        let mut whole = samples.to_vec();
        whole.resize(samples.len().max(rate), 0.0);
        stream.accept_waveform(SAMPLE_RATE.cast_signed(), &whole);
        self.inner.decode(&stream);
        let result = stream.get_result().ok_or(EngineError::NoResult)?;
        if self.is_whisper && result.tokens.len() >= stopped_at(whole.len()) {
            return Err(EngineError::RepeatedItself);
        }
        Ok(Heard {
            text: result.text.trim().to_owned(),
            language: Some(result.lang).filter(|found| !found.is_empty()),
        })
    }
}

/// An open text to speech model. It may be shared between threads.
pub struct Synthesizer {
    inner: OfflineTts,
}

impl Synthesizer {
    /// Opens the model of `files`, to run on `threads` threads.
    ///
    /// # Errors
    ///
    /// The same as [`Recognizer::open`].
    pub fn open(files: &SynthesizerFiles, threads: u16) -> Result<Self, EngineError> {
        let config = OfflineTtsConfig {
            model: OfflineTtsModelConfig {
                supertonic: OfflineTtsSupertonicModelConfig {
                    duration_predictor: Some(file(&files.duration_predictor)?),
                    text_encoder: Some(file(&files.text_encoder)?),
                    vector_estimator: Some(file(&files.vector_estimator)?),
                    vocoder: Some(file(&files.vocoder)?),
                    tts_json: Some(file(&files.settings)?),
                    unicode_indexer: Some(file(&files.characters)?),
                    voice_style: Some(file(&files.voices)?),
                },
                num_threads: i32::from(threads.max(1)),
                ..OfflineTtsModelConfig::default()
            },
            max_num_sentences: 1,
            ..OfflineTtsConfig::default()
        };
        Ok(Self {
            inner: OfflineTts::create(&config).ok_or(EngineError::NotOpened)?,
        })
    }

    /// How many voices the model has. They are numbered from 0.
    #[must_use]
    pub fn voices(&self) -> u32 {
        u32::try_from(self.inner.num_speakers()).unwrap_or(0)
    }

    /// Speaks `text` with the voice of number `voice`, in the language of the
    /// bare code `language`, `speed` times as fast as usual.
    ///
    /// The model speaks a language it does not know as if it were another,
    /// and does not say so: the caller checks the language first.
    ///
    /// # Errors
    ///
    /// [`EngineError::NulInText`], [`EngineError::NoSuchVoice`], and
    /// [`EngineError::NoSound`] when the library gives none.
    pub fn speak(
        &self,
        text: &str,
        voice: u32,
        language: &str,
        speed: f32,
    ) -> Result<Spoken, EngineError> {
        no_nul(text)?;
        if voice >= self.voices() {
            return Err(EngineError::NoSuchVoice(voice));
        }
        let config = GenerationConfig {
            sid: voice.cast_signed(),
            speed,
            num_steps: SUPERTONIC_STEPS,
            extra: Some(HashMap::from([(
                "lang".to_owned(),
                serde_json::Value::from(language),
            )])),
            ..GenerationConfig::default()
        };
        let made = self
            .inner
            .generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>)
            .ok_or(EngineError::NoSound)?;
        let sample_rate = u32::try_from(made.sample_rate()).unwrap_or(0);
        if made.samples().is_empty() || sample_rate == 0 {
            return Err(EngineError::NoSound);
        }
        Ok(Spoken {
            samples: made.samples().to_vec(),
            sample_rate,
        })
    }
}

/// The number of tokens that shows that the library stopped Whisper, for a
/// clip of `samples`: one less than it allows, because it counts the clip in
/// hundredths of a second and rounds down.
fn stopped_at(samples: usize) -> usize {
    let allowed = samples * TOKENS_PER_SECOND as usize / SAMPLE_RATE as usize;
    allowed.min(WHISPER_TOKENS) - 1
}

/// `path` as the library takes it, when there is a file.
fn file(path: &Path) -> Result<String, EngineError> {
    if !path.is_file() {
        return Err(EngineError::FileMissing(path.to_owned()));
    }
    let text = path
        .to_str()
        .ok_or_else(|| EngineError::PathNotUnicode(path.to_owned()))?;
    Ok(text.to_owned())
}

/// Refuses a text that would make the library panic.
fn no_nul(text: &str) -> Result<(), EngineError> {
    if text.contains('\0') {
        return Err(EngineError::NulInText);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{SAMPLE_RATE, stopped_at};

    #[test]
    fn the_token_limit_grows_with_the_clip_up_to_what_whisper_can_write() {
        let second = SAMPLE_RATE as usize;

        assert_eq!(stopped_at(second), 24);
        assert_eq!(stopped_at(4 * second), 99);
        assert_eq!(stopped_at(30 * second), 442);
    }
}
