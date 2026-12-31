//! Speech through `POST <base URL>/api/v1/tts/inference`, and the voice
//! list.
//!
//! The fields, formats and rates are those of
//! <https://docs.gnani.ai/api/TTS/tts-inference>, read on 2026-12-21.

use std::ops::RangeInclusive;

use async_trait::async_trait;
use serde::Serialize;
use speakmux_core::speech::{
    AudioFormat, AudioInput, Cloning, ErrorKind, ProviderError, Refusal, Speech, SpeechStream,
    TtsField, TtsProvider, TtsRequest, Voice,
};

use super::clone::{CLONING, Print};
use super::error::invalid_response;
use super::spoken::Chunks;
use super::voices::{self, CLONED, TIMBRE_2_5};
use super::{Answer, Gnani, language_code};
use crate::spoken::{EventAudio, WAV_RATE, invalid};
use crate::upstream;

/// The rates, in Hz, at which Gnani returns audio.
const RATES: [u32; 6] = [8_000, 16_000, 22_050, 24_000, 44_100, 48_000];

/// The speeds `timbre-v3.0` takes; Gnani names 0.8, 1.0 and 1.2 as the
/// supported ones.
const SPEEDS_3: RangeInclusive<f32> = 0.8..=1.2;

/// The speeds `timbre-v2.5` takes.
const SPEEDS_2_5: RangeInclusive<f32> = 0.85..=1.15;

/// The speed that asks for nothing.
const NORMAL_SPEED: f32 = 1.0;

/// The language that asks Gnani to find it from the script of the text.
const FIND_THE_LANGUAGE: &str = "auto";

/// The JSON body of a speech request.
#[derive(Serialize)]
struct SpeakBody<'a> {
    text: &'a str,
    model: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed: Option<f32>,
    /// The voice of the model for cloned voices, in place of `voice`.
    #[serde(skip_serializing_if = "Option::is_none")]
    speaker_embedding: Option<Print>,
    audio_config: AudioConfig,
}

/// What audio Gnani is asked for.
#[derive(Serialize)]
struct AudioConfig {
    sample_rate: u32,
    num_channels: u8,
    sample_width: u8,
    encoding: &'static str,
    container: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    bitrate: Option<&'static str>,
}

#[async_trait]
impl TtsProvider for Gnani {
    /// Synthesizes speech for one request.
    ///
    /// The body holds `text`, `model`, `voice`, `language` (the request's,
    /// as Gnani names it (a bare code gets the region `IN`), and `auto` when there is none,
    /// so Gnani finds it from the script), `speed` when the request sets one
    /// other than 1.0, and `audio_config`: mono, 16-bit, with WAV as
    /// `linear_pcm` in `wav` at 24000 Hz, as Deepgram and Gemini give it (Gnani's
    /// own default, 48000 Hz, makes files twice as large), PCM as `pcm_s16le` in `raw` at the
    /// rate asked for, MP3 in `mp3` at 128 kbit/s and 24000 Hz, and Opus as
    /// `oggopus` in `ogg` at 48000 Hz. Gnani has no field for instructions,
    /// so they are not sent and the speech lists them as ignored.
    ///
    /// For `vachana-vc-v1` the voice is what
    /// [`clone_voice`](Self::clone_voice) gave, and goes as
    /// `speaker_embedding`. That model has no field for a language either,
    /// which is then ignored too.
    ///
    /// # Errors
    ///
    /// Each of these is returned before anything is sent: an
    /// `UnsupportedCapability` refusal for a voice that is not one of the
    /// model's, when the model is one of Gnani's two, and on
    /// `vachana-vc-v1` for one that was not made from a recording, for FLAC,
    /// Ogg, WebM and MPEG-4 audio output, and for a speed outside 0.8 to 1.2
    /// on `timbre-v3.0` or 0.85 to 1.15 on `timbre-v2.5`, and for any but 1.0
    /// on `vachana-vc-v1`; and an
    /// `UnsupportedFormat` refusal for PCM at a rate other than 8000, 16000,
    /// 22050, 24000, 44100 or 48000 Hz. Returns `Auth` when the key is empty
    /// or cannot be sent as a header, `Timeout` or `Transport` when no
    /// answer arrives, and the error for the status when Gnani rejects the
    /// request. Returns `InvalidResponse` when a successful answer is JSON or
    /// empty, when WAV was asked for and the audio is not a WAV file, and
    /// when PCM was asked for and the audio is a WAV file.
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let body = body_of(&request, request.format)?;
        let post = self.context.http.post(self.speak.clone()).json(&body);
        let answer = self.send(post).await?;
        check_audio(&answer, request.format)?;
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: answer.body,
            format: request.format,
            ignored: ignored(&request),
            tokens: None,
        })
    }

    /// Synthesizes speech and gives the audio as it is made, for WAV, PCM
    /// and MP3: the body of [`synthesize`](Self::synthesize) goes to
    /// `/api/v1/tts/sse`, whose events hold the audio. For WAV the raw PCM is
    /// asked for, at 24000 Hz, and the header is written here. Gnani sends
    /// Opus only when all of it is made, so Opus is a whole answer.
    ///
    /// # Errors
    ///
    /// Those of [`synthesize`](Self::synthesize) that are known when the
    /// headers of the answer arrive. The audio gives the error of an `error`
    /// event, `Transport` when the answer ends without `complete`, and
    /// `InvalidResponse` when an event cannot be read, when there is no
    /// audio, and when a WAV file comes in place of raw PCM.
    async fn stream(&self, request: TtsRequest) -> Result<SpeechStream, ProviderError> {
        let asked = match request.format {
            AudioFormat::Opus => return self.synthesize(request).await.map(SpeechStream::from),
            AudioFormat::Wav => AudioFormat::Pcm16 {
                sample_rate: WAV_RATE,
            },
            other => other,
        };
        let body = body_of(&request, asked)?;
        let post = self
            .context
            .http
            .post(self.speak_events.clone())
            .json(&body);
        let answer = self.open(post).await?;
        if upstream::says_json(answer.headers()) {
            return Err(invalid(
                "the provider answered a speech request with JSON, not audio",
            ));
        }
        let reader = Chunks {
            credential: self.context.credential.clone(),
        };
        Ok(SpeechStream {
            format: request.format,
            ignored: ignored(&request),
            provider_requests: Vec::new(),
            as_made: true,
            audio: Box::new(EventAudio::new(answer, reader, request.format)),
        })
    }

    /// Lists the voices of `model`: the 34 voices of `timbre-v3.0`, each
    /// with all ten languages, the 42 of `timbre-v2.5`, each with the
    /// language it speaks best, and none for any other model. No request is
    /// sent.
    ///
    /// # Errors
    ///
    /// None: the list is fixed in code.
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(voices::of(model))
    }

    fn cloning(&self) -> Option<Cloning> {
        Some(CLONING)
    }

    /// Makes a voice from a WAV or MP3 recording (`clone.rs`).
    async fn clone_voice(&self, sample: AudioInput) -> Result<String, ProviderError> {
        self.make_voice(sample).await
    }
}

/// The JSON body that asks for `request` spoken in `format`.
///
/// # Errors
///
/// The refusals of [`synthesize`](TtsProvider::synthesize).
fn body_of(request: &TtsRequest, format: AudioFormat) -> Result<SpeakBody<'_>, ProviderError> {
    let body = SpeakBody {
        audio_config: audio_config(format)?,
        speed: speed(&request.model, request.speed)?,
        text: &request.input,
        model: &request.model,
        voice: None,
        language: None,
        speaker_embedding: None,
    };
    if request.model == CLONED {
        return Ok(SpeakBody {
            speaker_embedding: Some(Print::read(&request.voice)?),
            ..body
        });
    }
    voices::check(&request.model, &request.voice)?;
    let language = request.language.as_deref().and_then(language_code);
    Ok(SpeakBody {
        voice: Some(&request.voice),
        language: Some(language.unwrap_or_else(|| FIND_THE_LANGUAGE.to_owned())),
        ..body
    })
}

/// The fields `request` sets that Gnani has no field for: instructions, and
/// on the model for cloned voices the language.
fn ignored(request: &TtsRequest) -> Vec<TtsField> {
    let instructions = request.instructions.is_some();
    let language = request.model == CLONED && request.language.is_some();
    let instructions = instructions.then_some(TtsField::Instructions);
    let language = language.then_some(TtsField::Language);
    instructions.into_iter().chain(language).collect()
}

/// What to ask Gnani for to get audio in `format`.
///
/// # Errors
///
/// Returns an `UnsupportedFormat` refusal for PCM at a rate Gnani does not
/// return, and an `UnsupportedCapability` refusal for a format it does not
/// return at all.
fn audio_config(format: AudioFormat) -> Result<AudioConfig, ProviderError> {
    let config = |sample_rate, encoding, container, bitrate| AudioConfig {
        sample_rate,
        num_channels: 1,
        sample_width: 2,
        encoding,
        container,
        bitrate,
    };
    let lacking = |reason| {
        Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::Other(reason),
        ))
    };
    match format {
        AudioFormat::Wav => Ok(config(WAV_RATE, "linear_pcm", "wav", None)),
        AudioFormat::Pcm16 { sample_rate } if RATES.contains(&sample_rate) => {
            Ok(config(sample_rate, "pcm_s16le", "raw", None))
        }
        AudioFormat::Pcm16 { .. } => Err(ProviderError::refused(
            ErrorKind::UnsupportedFormat,
            Refusal::Other(
                "this provider returns PCM at 8000, 16000, 22050, 24000, 44100 or 48000 Hz only",
            ),
        )),
        AudioFormat::Mp3 => Ok(config(WAV_RATE, "linear_pcm", "mp3", Some("128k"))),
        AudioFormat::Opus => Ok(config(48_000, "oggopus", "ogg", None)),
        AudioFormat::Flac => lacking("this provider does not support FLAC output"),
        AudioFormat::Ogg => lacking("this provider returns Ogg only with Opus; ask for opus"),
        AudioFormat::Webm => lacking("this provider does not support WebM output"),
        AudioFormat::M4a => lacking("this provider does not support MPEG-4 audio output"),
    }
}

/// The speed to send for the speed a request sets on `model`: none for no
/// speed and for 1.0, and the speed itself within the model's range.
///
/// # Errors
///
/// Returns an `UnsupportedCapability` refusal for a speed outside the
/// model's range, and for one that is not a number.
fn speed(model: &str, requested: Option<f32>) -> Result<Option<f32>, ProviderError> {
    let (speeds, reason) = match model {
        CLONED => (
            NORMAL_SPEED..=NORMAL_SPEED,
            "this model takes no speaking speed",
        ),
        TIMBRE_2_5 => (
            SPEEDS_2_5,
            "this model takes a speaking speed from 0.85 to 1.15 only",
        ),
        _ => (
            SPEEDS_3,
            "this model takes a speaking speed from 0.8 to 1.2 only",
        ),
    };
    match requested {
        Some(speed) if speed == NORMAL_SPEED => Ok(None),
        Some(speed) if speeds.contains(&speed) => Ok(Some(speed)),
        Some(_) => Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::Other(reason),
        )),
        None => Ok(None),
    }
}

/// Checks that a successful answer is audio in `format`.
///
/// # Errors
///
/// Returns an `InvalidResponse` error, with fixed text, when the answer is
/// JSON or empty, when `format` is WAV and the audio does not start as a
/// WAV file, and when `format` is PCM and the audio does.
fn check_audio(answer: &Answer, format: AudioFormat) -> Result<(), ProviderError> {
    let problem = if answer.json {
        Some("the provider answered a speech request with JSON, not audio")
    } else if answer.body.is_empty() {
        Some("the provider answered a speech request with no audio")
    } else {
        let wav =
            answer.body.starts_with(b"RIFF") && answer.body.get(8..12) == Some(b"WAVE".as_slice());
        match format {
            AudioFormat::Wav if !wav => {
                Some("the provider's answer to a request for WAV is not a WAV file")
            }
            AudioFormat::Pcm16 { .. } if wav => {
                Some("the provider's answer to a request for raw PCM is a WAV file")
            }
            _ => None,
        }
    };
    problem.map_or(Ok(()), |message| {
        Err(invalid_response(answer.status, message))
    })
}
