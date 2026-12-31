//! Speech through `POST <base URL>/text-to-speech` and
//! `/text-to-speech/stream`, and the voice list.
//!
//! The fields, formats and rates are those of
//! <https://docs.sarvam.ai/api-reference/text-to-speech/convert> and of
//! Sarvam's Python library, read on 2026-12-31.

use std::ops::RangeInclusive;

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use speakmux_core::config::LanguageConfig;
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, Refusal, Speech, SpeechStream, TtsField, TtsProvider,
    TtsRequest, Voice, detect, join,
};

use super::error::invalid_response;
use super::voices::{self, LANGUAGES};
use super::{Answer, Sarvam, language_code};
use crate::spoken::{BodyAudio, WAV_RATE, invalid};
use crate::upstream;

/// The rates, in Hz, at which Sarvam returns a whole answer.
const RATES: [u32; 7] = [8_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000];

/// The highest rate, in Hz, at which Sarvam streams.
const FASTEST_STREAM: u32 = 24_000;

/// The speeds Sarvam takes.
const SPEEDS: RangeInclusive<f32> = 0.5..=2.0;

/// The speed that asks for nothing.
const NORMAL_SPEED: f32 = 1.0;

/// The language of a text whose script names none of Sarvam's: that of Latin
/// letters.
const ENGLISH: &str = "en-IN";

/// The JSON body of a speech request.
#[derive(Serialize)]
struct SpeakBody<'a> {
    text: &'a str,
    language_code: String,
    speaker: &'a str,
    model: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pace: Option<f32>,
    speech_sample_rate: u32,
    output_audio_codec: &'static str,
}

#[async_trait]
impl TtsProvider for Sarvam {
    /// Synthesizes speech for one request.
    ///
    /// The body holds `text`, `language_code`, `speaker`, `model`, `pace` when
    /// the request sets a speed other than 1.0, `output_audio_codec` and
    /// `speech_sample_rate`: WAV, MP3 and FLAC as `wav`, `mp3` and `flac` at
    /// 24000 Hz, PCM as `linear16` at the rate asked for, and Opus as `opus`
    /// at 24000 Hz. Sarvam needs a language, so with none in the request it is
    /// found from the script of the text, and is English for Latin letters.
    /// Sarvam has no field for instructions, so they are not sent and the
    /// speech lists them as ignored.
    ///
    /// The audio is the base64 of the answer's `audios`.
    ///
    /// # Errors
    ///
    /// Each of these is returned before anything is sent: an
    /// `UnsupportedCapability` refusal for a voice that is not one of the
    /// model's, when the model is one of Sarvam's two, for Ogg, WebM and
    /// MPEG-4 audio output, and for a speed outside 0.5 to 2.0; and an
    /// `UnsupportedFormat` refusal for PCM at a rate Sarvam does not have.
    /// Returns `Auth` when the key is empty or cannot be sent as a header,
    /// `Timeout` or `Transport` when no answer arrives, and the error for the
    /// status when Sarvam rejects the request. Returns `InvalidResponse` when
    /// a successful answer has no audio that can be read, when WAV was asked
    /// for and the audio is not a WAV file, and when PCM was asked for and the
    /// audio is one.
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let body = body_of(&request)?;
        let post = self.context.http.post(self.speak.clone()).json(&body);
        let answer = self.send(post).await?;
        let speech = read(&answer, request.format)?;
        Ok(Speech {
            ignored: ignored(&request),
            ..speech
        })
    }

    /// Synthesizes speech and gives the audio as it arrives, in every format
    /// of [`synthesize`](Self::synthesize): the same body goes to
    /// `/text-to-speech/stream`, whose answer is the audio itself. Sarvam
    /// streams at 24000 Hz at most, so PCM at a higher rate is a whole answer.
    ///
    /// # Errors
    ///
    /// Those of [`synthesize`](Self::synthesize) that are known when the
    /// headers of the answer arrive. The audio gives `Transport` when the
    /// connection ends before the body does, and `InvalidResponse` when PCM
    /// was asked for and a WAV file comes.
    async fn stream(&self, request: TtsRequest) -> Result<SpeechStream, ProviderError> {
        let body = body_of(&request)?;
        if body.speech_sample_rate > FASTEST_STREAM {
            return self.synthesize(request).await.map(SpeechStream::from);
        }
        let post = self
            .context
            .http
            .post(self.speak_stream.clone())
            .json(&body);
        let answer = self.open(post).await?;
        if upstream::says_json(answer.headers()) {
            return Err(invalid(
                "the provider answered a request for streamed speech with JSON, not audio",
            ));
        }
        Ok(SpeechStream {
            format: request.format,
            ignored: ignored(&request),
            provider_requests: Vec::new(),
            as_made: true,
            audio: Box::new(BodyAudio::new(answer, request.format)),
        })
    }

    /// Lists the voices of `model`: those of `bulbul:v4-flash`, each with the
    /// language in its name, the 37 of `bulbul:v3`, each with all eleven
    /// languages, and none for any other model. No request is sent.
    ///
    /// # Errors
    ///
    /// None: the list is fixed in code.
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(voices::of(model))
    }
}

/// The JSON body that asks for `request`.
///
/// # Errors
///
/// The refusals of [`synthesize`](TtsProvider::synthesize).
fn body_of(request: &TtsRequest) -> Result<SpeakBody<'_>, ProviderError> {
    voices::check(&request.model, &request.voice)?;
    let (output_audio_codec, speech_sample_rate) = codec(request.format)?;
    Ok(SpeakBody {
        text: &request.input,
        language_code: language_of(request),
        speaker: &request.voice,
        model: &request.model,
        pace: pace(request.speed)?,
        speech_sample_rate,
        output_audio_codec,
    })
}

/// The language to send: the one `request` names, else the one its text is
/// written in when Sarvam speaks it, else English.
fn language_of(request: &TtsRequest) -> String {
    let named = request.language.as_deref().and_then(language_code);
    named.unwrap_or_else(|| {
        detect(&request.input, &LanguageConfig::default())
            .filter(|found| LANGUAGES.iter().any(|code| code.starts_with(found)))
            .and_then(language_code)
            .unwrap_or_else(|| ENGLISH.to_owned())
    })
}

/// The fields `request` sets that Sarvam has no field for.
fn ignored(request: &TtsRequest) -> Vec<TtsField> {
    let instructions = request.instructions.is_some();
    instructions
        .then_some(TtsField::Instructions)
        .into_iter()
        .collect()
}

/// The codec and the rate to ask Sarvam for to get audio in `format`.
///
/// # Errors
///
/// Returns an `UnsupportedFormat` refusal for PCM at a rate Sarvam does not
/// return, and an `UnsupportedCapability` refusal for a format it does not
/// return at all.
fn codec(format: AudioFormat) -> Result<(&'static str, u32), ProviderError> {
    let refused = |kind, reason| Err(ProviderError::refused(kind, Refusal::Other(reason)));
    let lacking = |reason| refused(ErrorKind::UnsupportedCapability, reason);
    match format {
        AudioFormat::Wav => Ok(("wav", WAV_RATE)),
        AudioFormat::Mp3 => Ok(("mp3", WAV_RATE)),
        AudioFormat::Flac => Ok(("flac", WAV_RATE)),
        AudioFormat::Opus => Ok(("opus", WAV_RATE)),
        AudioFormat::Pcm16 { sample_rate } if RATES.contains(&sample_rate) => {
            Ok(("linear16", sample_rate))
        }
        AudioFormat::Pcm16 { .. } => refused(
            ErrorKind::UnsupportedFormat,
            "this provider returns PCM at 8000, 16000, 22050, 24000, 32000, 44100 or 48000 Hz only",
        ),
        AudioFormat::Ogg => lacking("this provider returns Ogg only with Opus; ask for opus"),
        AudioFormat::Webm => lacking("this provider does not support WebM output"),
        AudioFormat::M4a => lacking("this provider does not support MPEG-4 audio output"),
    }
}

/// The pace to send for the speed a request sets: none for no speed and for
/// 1.0, and the speed itself within [`SPEEDS`].
///
/// # Errors
///
/// Returns an `UnsupportedCapability` refusal for a speed outside [`SPEEDS`],
/// and for one that is not a number.
fn pace(requested: Option<f32>) -> Result<Option<f32>, ProviderError> {
    match requested {
        Some(speed) if speed == NORMAL_SPEED => Ok(None),
        Some(speed) if SPEEDS.contains(&speed) => Ok(Some(speed)),
        Some(_) => Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::Other("this provider takes a speaking speed from 0.5 to 2.0 only"),
        )),
        None => Ok(None),
    }
}

/// The answer of a speech request, with only the field the adapter reads.
#[derive(Deserialize)]
struct Spoken {
    audios: Vec<String>,
}

/// The speech of a successful answer, in `format`. One text gives one entry
/// of `audios`; should there be more, WAV and PCM are joined.
///
/// # Errors
///
/// Returns an `InvalidResponse` error, with fixed text, when the answer has no
/// `audios`, when one is empty or not base64, when `format` is WAV and the
/// audio does not start as a WAV file, when `format` is PCM and the audio
/// does, and when there are several that cannot be joined.
fn read(answer: &Answer, format: AudioFormat) -> Result<Speech, ProviderError> {
    let wrong = |message| invalid_response(answer.status, message);
    let spoken: Spoken = serde_json::from_slice(&answer.body)
        .map_err(|_| wrong("the provider's speech answer has no audio that can be read"))?;
    let mut pieces = Vec::with_capacity(spoken.audios.len());
    for audio in &spoken.audios {
        let audio = STANDARD
            .decode(audio)
            .map_err(|_| wrong("the audio in the provider's answer is not base64"))?;
        let wav = audio.starts_with(b"RIFF") && audio.get(8..12) == Some(b"WAVE".as_slice());
        match format {
            _ if audio.is_empty() => {
                return Err(wrong(
                    "the provider answered a speech request with no audio",
                ));
            }
            AudioFormat::Wav if !wav => {
                return Err(wrong(
                    "the provider's answer to a request for WAV is not a WAV file",
                ));
            }
            AudioFormat::Pcm16 { .. } if wav => {
                return Err(wrong(
                    "the provider's answer to a request for raw PCM is a WAV file",
                ));
            }
            _ => pieces.push(Speech {
                audio: Bytes::from(audio),
                format,
                ignored: Vec::new(),
                tokens: None,
                provider_requests: Vec::new(),
            }),
        }
    }
    if pieces.len() > 1 {
        return join(&pieces)
            .map_err(|_| wrong("the provider's answer has several pieces of audio"));
    }
    pieces
        .pop()
        .ok_or_else(|| wrong("the provider answered a speech request with no audio"))
}
