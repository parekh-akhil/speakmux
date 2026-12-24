//! Speech through `POST <base URL>/speak`, and the voice list.
//!
//! The parameters are those of
//! <https://developers.deepgram.com/reference/text-to-speech/speak-request>,
//! and the encodings, containers and rates those of
//! <https://developers.deepgram.com/docs/tts-media-output-settings>.

use std::ops::RangeInclusive;

use async_trait::async_trait;
use serde::Serialize;
use speakmux_core::speech::{
    AudioFormat, BilledCost, ErrorKind, ProviderError, Refusal, Speech, SpeechStream, TtsField,
    TtsProvider, TtsRequest, Voice,
};
use url::Url;

use super::error::invalid_response;
use super::{Answer, Deepgram, request_id, voices};
use crate::spoken::{BodyAudio, invalid};
use crate::upstream;

/// The rates, in Hz, at which Deepgram returns `linear16`, the encoding of
/// PCM.
const PCM_RATES: [u32; 5] = [8_000, 16_000, 24_000, 32_000, 48_000];

/// The speeds Deepgram takes. It says that a speed is "not yet supported in
/// all languages".
const SPEEDS: RangeInclusive<f32> = 0.7..=1.5;

/// The speed that asks for nothing.
const NORMAL_SPEED: f32 = 1.0;

/// The JSON body of a speech request.
#[derive(Serialize)]
struct SpeakBody<'a> {
    text: &'a str,
}

#[async_trait]
impl TtsProvider for Deepgram {
    /// Synthesizes speech for one request.
    ///
    /// The body is `{"text": ...}`. The query holds `model`, the request's
    /// model and voice joined by `-` (`aura-2` and `thalia-en` give
    /// `aura-2-thalia-en`), then the format: WAV as
    /// `encoding=linear16&container=wav`, PCM as
    /// `encoding=linear16&container=none&sample_rate=<rate>`, MP3 as
    /// `encoding=mp3`, Opus (in Ogg) as `encoding=opus` and FLAC as
    /// `encoding=flac`; then `speed` when the request sets one other than
    /// 1.0. Deepgram has no field for a language, which is the voice's, or
    /// for instructions, so neither is sent and the speech lists each that
    /// was set as ignored.
    ///
    /// # Errors
    ///
    /// Each of these is returned before anything is sent: an
    /// `UnsupportedCapability` refusal for a voice that is not one of the
    /// model's, when the model is `aura-2`, for Ogg, WebM and MPEG-4 audio
    /// output, and for a speed outside 0.7 to 1.5; and an
    /// `UnsupportedFormat` refusal for PCM at a rate other than 8000, 16000,
    /// 24000, 32000 or 48000 Hz. Returns `Auth` when the key is empty or
    /// cannot be sent as a header, `Timeout` or `Transport` when no answer
    /// arrives, and the error for the status when Deepgram rejects the
    /// request. Returns `InvalidResponse` when a successful answer is JSON or
    /// empty, when WAV was asked for and the audio is not a WAV file, and
    /// when PCM was asked for and the audio is a WAV file.
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let answer = self.send(self.speaking(&request)?).await?;
        check_audio(&answer, request.format)?;
        Ok(Speech {
            audio: answer.body,
            format: request.format,
            ignored: ignored(&request),
            tokens: None,
            provider_requests: answer.request_id.into_iter().collect(),
        })
    }

    /// Synthesizes speech and gives the audio as it arrives, in every format
    /// of [`synthesize`](Self::synthesize): Deepgram sends the body of the
    /// same request while it makes it, so the request is the same too. The
    /// two lengths in the header of its WAV files are placeholders.
    ///
    /// # Errors
    ///
    /// Those of [`synthesize`](Self::synthesize) that are known when the
    /// headers of the answer arrive. The audio gives `Transport` when the
    /// connection ends before the body does, and `InvalidResponse` when PCM
    /// was asked for and a WAV file comes.
    async fn stream(&self, request: TtsRequest) -> Result<SpeechStream, ProviderError> {
        let answer = self.open(self.speaking(&request)?).await?;
        if upstream::says_json(answer.headers()) {
            return Err(invalid(
                "the provider answered a speech request with JSON, not audio",
            ));
        }
        Ok(SpeechStream {
            format: request.format,
            ignored: ignored(&request),
            provider_requests: request_id(&answer).into_iter().collect(),
            as_made: true,
            audio: Box::new(BodyAudio::new(answer, request.format)),
        })
    }

    /// Lists the voices of `model`: the 90 voices of Aura-2 for `aura-2`,
    /// each with the language it speaks, and none for any other model. No
    /// request is sent.
    ///
    /// # Errors
    ///
    /// None: the list is fixed in code.
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(voices::of(model))
    }

    /// What Deepgram billed for the request it numbered `request`
    /// ([`Deepgram::billed_cost`]).
    async fn billed_cost(&self, request: &str) -> Option<Result<BilledCost, ProviderError>> {
        Some(Deepgram::billed_cost(self, request).await)
    }
}

impl Deepgram {
    /// The call that speaks `request`, without the key.
    ///
    /// # Errors
    ///
    /// The refusals of [`synthesize`](TtsProvider::synthesize).
    fn speaking(&self, request: &TtsRequest) -> Result<reqwest::RequestBuilder, ProviderError> {
        voices::check(&request.model, &request.voice)?;
        let encoding = encoding(request.format)?;
        let speed = speed(request.speed)?;
        let url = speak_url(&self.speak, request, &encoding, speed);
        let body = SpeakBody {
            text: &request.input,
        };
        Ok(self.context.http.post(url).json(&body))
    }
}

/// The fields `request` sets that Deepgram has no field for.
fn ignored(request: &TtsRequest) -> Vec<TtsField> {
    [
        (TtsField::Instructions, request.instructions.is_some()),
        (TtsField::Language, request.language.is_some()),
    ]
    .into_iter()
    .filter_map(|(field, ignored)| ignored.then_some(field))
    .collect()
}

/// The address of a synthesis of `request`: `speak` with the model, the
/// `encoding` pairs and the speed added to its query.
fn speak_url(
    speak: &Url,
    request: &TtsRequest,
    encoding: &[(&str, String)],
    speed: Option<f32>,
) -> Url {
    let mut url = speak.clone();
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("model", &format!("{}-{}", request.model, request.voice));
        for (name, value) in encoding {
            query.append_pair(name, value);
        }
        if let Some(speed) = speed {
            query.append_pair("speed", &speed.to_string());
        }
    }
    url
}

/// The query pairs that ask Deepgram for audio in `format`.
///
/// # Errors
///
/// Returns an `UnsupportedFormat` refusal for PCM at a rate Deepgram does
/// not return, and an `UnsupportedCapability` refusal for a format it does
/// not return at all.
fn encoding(format: AudioFormat) -> Result<Vec<(&'static str, String)>, ProviderError> {
    let pairs = |pairs: &[(&'static str, &str)]| {
        pairs
            .iter()
            .map(|(name, value)| (*name, (*value).to_owned()))
            .collect()
    };
    let lacking = |reason| {
        Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::Other(reason),
        ))
    };
    match format {
        AudioFormat::Wav => Ok(pairs(&[("encoding", "linear16"), ("container", "wav")])),
        AudioFormat::Pcm16 { sample_rate } if PCM_RATES.contains(&sample_rate) => Ok(vec![
            ("encoding", "linear16".to_owned()),
            ("container", "none".to_owned()),
            ("sample_rate", sample_rate.to_string()),
        ]),
        AudioFormat::Pcm16 { .. } => Err(ProviderError::refused(
            ErrorKind::UnsupportedFormat,
            Refusal::Other(
                "this provider returns PCM at 8000, 16000, 24000, 32000 or 48000 Hz only",
            ),
        )),
        AudioFormat::Mp3 => Ok(pairs(&[("encoding", "mp3")])),
        AudioFormat::Opus => Ok(pairs(&[("encoding", "opus")])),
        AudioFormat::Flac => Ok(pairs(&[("encoding", "flac")])),
        AudioFormat::Ogg => lacking("this provider does not support Ogg output"),
        AudioFormat::Webm => lacking("this provider does not support WebM output"),
        AudioFormat::M4a => lacking("this provider does not support MPEG-4 audio output"),
    }
}

/// The speed to send for the speed a request sets: none for no speed and
/// for 1.0, which asks for the normal pace, and the speed itself within
/// [`SPEEDS`].
///
/// # Errors
///
/// Returns an `UnsupportedCapability` refusal for a speed outside
/// [`SPEEDS`], and for one that is not a number.
fn speed(requested: Option<f32>) -> Result<Option<f32>, ProviderError> {
    match requested {
        Some(speed) if speed == NORMAL_SPEED => Ok(None),
        Some(speed) if SPEEDS.contains(&speed) => Ok(Some(speed)),
        Some(_) => Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::Other("this provider takes a speaking speed from 0.7 to 1.5 only"),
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
