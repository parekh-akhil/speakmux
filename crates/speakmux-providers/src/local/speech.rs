//! Text to speech with a model on this computer.
//!
//! A text is spoken a few sentences at a time, so that the first are heard
//! while the others are made. The model makes speech several times faster than
//! it plays.

use std::collections::VecDeque;
use std::num::NonZeroUsize;

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use speakmux_core::speech::{
    AudioFormat, AudioSource, ErrorKind, ProviderError, Refusal, Resampler, Speech, SpeechStream,
    TtsField, TtsProvider, TtsRequest, Voice, split,
};
use speakmux_local::host::{Spoken, Wanted};
use speakmux_local::models::{MODELS, Side};
use speakmux_local::wire::{ANY_LANGUAGE, Line};

use super::{Local, Running, bare, cannot, failed};
use crate::spoken::{invalid, wav_header};

/// What a model for speech can be asked.
pub(super) struct Speaker {
    /// Its voices, in the order of their numbers in the model.
    pub(super) voices: &'static [SpeakerVoice],
    /// The languages it speaks.
    pub(super) languages: &'static [&'static str],
}

/// A voice of a model.
pub(super) struct SpeakerVoice {
    /// What a request calls it.
    pub(super) id: &'static str,
    /// Its name for people.
    pub(super) name: &'static str,
    /// The one language it speaks; `None` when it speaks all of its model.
    pub(super) language: Option<&'static str>,
}

const fn voice(
    id: &'static str,
    name: &'static str,
    language: Option<&'static str>,
) -> SpeakerVoice {
    SpeakerVoice { id, name, language }
}

/// Supertonic. The voices are in the order of its file. The makers have names
/// for them (F1 to M5) that the file does not hold; the first five sound like
/// women and the others like men. The languages are those its makers list.
static SUPERTONIC: Speaker = Speaker {
    voices: &[
        voice("female-1", "Female 1", None),
        voice("female-2", "Female 2", None),
        voice("female-3", "Female 3", None),
        voice("female-4", "Female 4", None),
        voice("female-5", "Female 5", None),
        voice("male-1", "Male 1", None),
        voice("male-2", "Male 2", None),
        voice("male-3", "Male 3", None),
        voice("male-4", "Male 4", None),
        voice("male-5", "Male 5", None),
    ],
    languages: &[
        "ar", "bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hi", "hr", "hu", "id",
        "it", "ja", "ko", "lt", "lv", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "tr", "uk",
        "vi",
    ],
};

/// Paradee. A voice has one language, and reads every text as that language.
/// The identifiers are those of its makers; the names say the language, because
/// a list of names is all that some pages show.
static PARADEE: Speaker = Speaker {
    voices: &[
        voice("af_heart", "Heart (American English)", Some("en-US")),
        voice("bf_isabella", "Isabella (British English)", Some("en-GB")),
        voice("am_puck", "Puck (American English)", Some("en-US")),
        voice("bm_fable", "Fable (British English)", Some("en-GB")),
        voice("hf_alpha", "Alpha (Hindi)", Some("hi")),
        voice("hm_omega", "Omega (Hindi)", Some("hi")),
        voice("ff_siwis", "Siwis (French)", Some("fr")),
        voice("em_alex", "Alex (Spanish)", Some("es")),
    ],
    languages: &["en", "es", "fr", "hi"],
};

/// What the model called `model` can be asked.
pub(super) fn speaker(model: &str) -> &'static Speaker {
    if model.starts_with("paradee-") {
        &PARADEE
    } else {
        &SUPERTONIC
    }
}

/// The speeds the makers of Supertonic name, which Paradee speaks at too. Over
/// 1 it is not the model that hurries, see `pace` of [`speakmux_local`].
const SPEEDS: std::ops::RangeInclusive<f32> = 0.7..=2.0;

/// The rates, in Hz, that PCM may be asked for.
const PCM_RATES: [u32; 7] = [8_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000];

/// The most characters of the first piece of a text, for a first word soon.
const FIRST: NonZeroUsize = NonZeroUsize::new(120).unwrap();

/// The most characters of the others: what the makers give the model at a
/// time.
const OTHERS: NonZeroUsize = NonZeroUsize::new(300).unwrap();

#[async_trait]
impl TtsProvider for Local {
    /// Speaks a text with a model on this computer, as WAV at the rate of the
    /// model (44100 Hz for Supertonic, 24000 Hz for Paradee), or as PCM.
    ///
    /// # Errors
    ///
    /// Refuses, before the model is started, any other format or rate
    /// (`UnsupportedCapability`, `UnsupportedFormat`), a voice the model does
    /// not have, a speed it does not speak at, a text without a letter or
    /// digit, a language or letters it or the voice does not speak
    /// (`UnsupportedLanguage`), and a model that is not on this computer (`Upstream`). Any request is refused
    /// in a build without the speech library.
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let ignored = ignored(&request);
        let format = request.format;
        let mut speaking = self.speaking(request).await?;
        let mut pcm = BytesMut::new();
        while let Some(piece) = speaking.pcm().await? {
            pcm.extend_from_slice(&piece);
        }
        let audio = match speaking.wav_rate() {
            Some(rate) => {
                let mut file = BytesMut::from(wav_header(rate, Some(pcm.len())));
                file.extend_from_slice(&pcm);
                file.freeze()
            }
            None => pcm.freeze(),
        };
        Ok(Speech {
            audio,
            format,
            ignored,
            tokens: None,
            provider_requests: Vec::new(),
        })
    }

    /// Speaks a text and gives the sound of each few sentences as soon as they
    /// are spoken.
    ///
    /// # Errors
    ///
    /// Those of [`synthesize`](Self::synthesize), until the first sentences
    /// are spoken; what fails later is an error of the audio.
    async fn stream(&self, request: TtsRequest) -> Result<SpeechStream, ProviderError> {
        let ignored = ignored(&request);
        let format = request.format;
        let mut speaking = self.speaking(request).await?;
        let mut first = speaking.pcm().await?.unwrap_or_default();
        if let Some(rate) = speaking.wav_rate() {
            let mut begun = BytesMut::from(wav_header(rate, None));
            begun.extend_from_slice(&first);
            first = begun.freeze();
        }
        Ok(SpeechStream {
            format,
            ignored,
            provider_requests: Vec::new(),
            as_made: true,
            audio: Box::new(Rest {
                first: Some(first),
                speaking,
            }),
        })
    }

    /// Lists the voices of a model for speech. One without a language speaks
    /// all that the model does.
    ///
    /// # Errors
    ///
    /// None: the list is fixed in code.
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        let speaks =
            |known: &speakmux_local::models::Model| known.name == model && known.side == Side::Tts;
        if !MODELS.iter().any(speaks) {
            return Ok(Vec::new());
        }
        let voice = |voice: &SpeakerVoice| Voice {
            id: voice.id.to_owned(),
            name: voice.name.to_owned(),
            languages: voice.language.map(str::to_owned).into_iter().collect(),
        };
        Ok(speaker(model).voices.iter().map(voice).collect())
    }
}

/// The fields `request` sets that the model has no use for.
fn ignored(request: &TtsRequest) -> Vec<TtsField> {
    let told = request.instructions.as_deref();
    let told = told.is_some_and(|words| !words.trim().is_empty());
    told.then_some(TtsField::Instructions).into_iter().collect()
}

impl Local {
    /// Checks `request` and makes it ready to be spoken.
    async fn speaking(&self, request: TtsRequest) -> Result<Speaking, ProviderError> {
        let running = self.running()?;
        let model = running.model(&request.model, Side::Tts)?;
        let refused = |kind, refusal| Err(ProviderError::refused(kind, refusal));
        let rate = match request.format {
            AudioFormat::Wav => None,
            AudioFormat::Pcm16 { sample_rate } if PCM_RATES.contains(&sample_rate) => {
                Some(sample_rate)
            }
            AudioFormat::Pcm16 { .. } => {
                return refused(
                    ErrorKind::UnsupportedFormat,
                    Refusal::Other("a model on this computer does not make PCM at this rate"),
                );
            }
            _ => return Err(cannot("a model on this computer makes WAV and PCM only")),
        };
        let speaker = speaker(model.name);
        let mut voices = (0..).zip(speaker.voices);
        let Some((voice, spoken)) = voices.find(|(_, voice)| voice.id == request.voice) else {
            return refused(ErrorKind::UnsupportedCapability, Refusal::UnknownVoice);
        };
        let speed = request.speed.unwrap_or(1.0);
        if !SPEEDS.contains(&speed) {
            return Err(cannot(
                "this model speaks at 0.7 to 2 times the usual speed",
            ));
        }
        let language = request.language.as_deref().filter(|code| !code.is_empty());
        let language = language.map_or_else(|| ANY_LANGUAGE.to_owned(), bare);
        if language != ANY_LANGUAGE && !speaker.languages.contains(&language.as_str()) {
            return refused(
                ErrorKind::UnsupportedLanguage,
                Refusal::Other("this model does not speak the language"),
            );
        }
        if let Some(only) = spoken.language.map(bare) {
            if language != ANY_LANGUAGE && language != only {
                return refused(
                    ErrorKind::UnsupportedLanguage,
                    Refusal::Other("this voice speaks another language"),
                );
            }
            if !can_read(&request.input, &only) {
                return refused(
                    ErrorKind::UnsupportedLanguage,
                    Refusal::Other("this voice cannot read the letters of the text"),
                );
            }
        }
        let texts = texts(&request.input);
        if texts.is_empty() {
            return Err(cannot("the text has no letter and no digit to speak"));
        }
        Ok(Speaking {
            wanted: running.wanted(model).await?,
            running: running.clone(),
            texts,
            voice,
            language,
            speed,
            rate,
            made: None,
            resampler: None,
        })
    }
}

/// Whether a voice that speaks only `language` can read most letters of `text`.
/// It would leave out the others, or say something else for them.
fn can_read(text: &str, language: &str) -> bool {
    let known = |letter: &char| {
        *letter < '\u{250}' || (language == "hi" && ('\u{900}'..='\u{97F}').contains(letter))
    };
    let letters = || text.chars().filter(|sign| sign.is_alphabetic());
    letters().filter(known).count() * 2 >= letters().count()
}

/// The pieces of `text` to speak one after the other. One without a letter or
/// digit is left out: the model makes a sound for it that is no word.
pub(super) fn texts(text: &str) -> VecDeque<String> {
    let first = split(text, FIRST).first().copied().unwrap_or_default();
    let rest = text.split_once(first).map_or("", |(_, rest)| rest);
    std::iter::once(first)
        .chain(split(rest, OTHERS))
        .filter(|piece| piece.chars().any(char::is_alphanumeric))
        .map(str::to_owned)
        .collect()
}

/// A text while it is spoken.
struct Speaking {
    running: Running,
    wanted: Wanted,
    /// What is still to be spoken.
    texts: VecDeque<String>,
    voice: u32,
    language: String,
    speed: f32,
    /// The rate asked for; `None` for that of the model.
    rate: Option<u32>,
    /// The rate of the model, once it has spoken.
    made: Option<u32>,
    resampler: Option<Resampler>,
}

impl Speaking {
    /// The sound of the next piece, or `None` after the last.
    async fn pcm(&mut self) -> Result<Option<Bytes>, ProviderError> {
        let Some(text) = self.texts.pop_front() else {
            // What the change of the rate still holds back.
            return Ok(self.resampler.take().map(|mut last| last.end()));
        };
        let line = Line {
            text,
            voice: self.voice,
            language: self.language.clone(),
            speed: self.speed,
        };
        let Running { speech, keep, .. } = &self.running;
        let spoken = speech.host.speak(&self.wanted, *keep, line).await;
        let Spoken { pcm, sample_rate } = spoken.map_err(failed)?;
        match self.made.replace(sample_rate) {
            None => {
                let rate = self.rate.unwrap_or(sample_rate);
                self.resampler = Resampler::new(sample_rate, rate);
            }
            Some(before) if before != sample_rate => {
                return Err(invalid("the model changed its sample rate"));
            }
            Some(_) => {}
        }
        Ok(Some(match &mut self.resampler {
            Some(resampler) => resampler.push(&pcm),
            None => pcm,
        }))
    }

    /// The rate of the WAV file that was asked for; `None` for PCM.
    fn wav_rate(&self) -> Option<u32> {
        self.made.filter(|_| self.rate.is_none())
    }
}

/// The audio of a stream: what was made before it was given, and the rest.
struct Rest {
    first: Option<Bytes>,
    speaking: Speaking,
}

#[async_trait]
impl AudioSource for Rest {
    async fn next(&mut self) -> Result<Option<Bytes>, ProviderError> {
        match self.first.take() {
            Some(first) => Ok(Some(first)),
            None => self.speaking.pcm().await,
        }
    }
}
