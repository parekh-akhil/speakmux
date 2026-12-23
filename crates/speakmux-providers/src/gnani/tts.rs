//! Speech through `POST <base URL>/api/v1/tts/inference`, and the voice
//! list.
//!
//! The fields, formats and rates are those of
//! <https://docs.gnani.ai/api/TTS/tts-inference>, read on 2026-12-21.

use std::ops::RangeInclusive;

use async_trait::async_trait;
use serde::Serialize;
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, Refusal, Speech, TtsField, TtsProvider, TtsRequest,
    Voice,
};

use super::error::invalid_response;
use super::voices::{self, TIMBRE_2_5};
use super::{Answer, Gnani, language_code};

/// The rates, in Hz, at which Gnani returns audio.
const RATES: [u32; 6] = [8_000, 16_000, 22_050, 24_000, 44_100, 48_000];

/// The rate WAV is asked for at, as Deepgram and Gemini give it; Gnani's
/// own default, 48000 Hz, makes files twice as large.
const WAV_RATE: u32 = 24_000;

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
    voice: &'a str,
    language: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed: Option<f32>,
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
    /// `linear_pcm` in `wav` at 24000 Hz, PCM as `pcm_s16le` in `raw` at the
    /// rate asked for, MP3 in `mp3` at 128 kbit/s and 24000 Hz, and Opus as
    /// `oggopus` in `ogg` at 48000 Hz. Gnani has no field for instructions,
    /// so they are not sent and the speech lists them as ignored.
    ///
    /// # Errors
    ///
    /// Each of these is returned before anything is sent: an
    /// `UnsupportedCapability` refusal for a voice that is not one of the
    /// model's, when the model is one of Gnani's two, for FLAC, Ogg, WebM and
    /// MPEG-4 audio output, and for a speed outside 0.8 to 1.2 on
    /// `timbre-v3.0` or 0.85 to 1.15 on `timbre-v2.5`; and an
    /// `UnsupportedFormat` refusal for PCM at a rate other than 8000, 16000,
    /// 22050, 24000, 44100 or 48000 Hz. Returns `Auth` when the key is empty
    /// or cannot be sent as a header, `Timeout` or `Transport` when no
    /// answer arrives, and the error for the status when Gnani rejects the
    /// request. Returns `InvalidResponse` when a successful answer is JSON or
    /// empty, when WAV was asked for and the audio is not a WAV file, and
    /// when PCM was asked for and the audio is a WAV file.
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        voices::check(&request.model, &request.voice)?;
        let audio_config = audio_config(request.format)?;
        let speed = speed(&request.model, request.speed)?;
        let body = SpeakBody {
            text: &request.input,
            model: &request.model,
            voice: &request.voice,
            language: request
                .language
                .as_deref()
                .and_then(language_code)
                .unwrap_or_else(|| FIND_THE_LANGUAGE.to_owned()),
            speed,
            audio_config,
        };
        let post = self.context.http.post(self.speak.clone()).json(&body);
        let answer = self.send(post).await?;
        check_audio(&answer, request.format)?;
        let ignored = request
            .instructions
            .is_some()
            .then_some(TtsField::Instructions)
            .into_iter()
            .collect();
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: answer.body,
            format: request.format,
            ignored,
            tokens: None,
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
    let (speeds, reason) = if model == TIMBRE_2_5 {
        (
            SPEEDS_2_5,
            "this model takes a speaking speed from 0.85 to 1.15 only",
        )
    } else {
        (
            SPEEDS_3,
            "this model takes a speaking speed from 0.8 to 1.2 only",
        )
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
    let problem = if answer.is_json() {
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
