//! Speech through the Interactions endpoint, and the voice list.
//!
//! The fields are those of the REST example of
//! <https://ai.google.dev/gemini-api/docs/speech-generation>. The voice goes
//! in `generation_config.speech_config`, as that page shows; the API
//! reference (<https://ai.google.dev/api/interactions-api>) names the field
//! `structured_speech_config`. Renaming the field of [`GenerationConfig`] is
//! the whole change if the live call shows the reference's name to be the
//! one that works.

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use serde::Serialize;
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, Refusal, Speech, SpeechStream, Tokens, TtsField,
    TtsProvider, TtsRequest, Voice,
};

use super::error::invalid_response;
use super::interaction::Way;
use super::spoken::Deltas;
use super::{Gemini, interaction, voices};
use crate::spoken::{EventAudio, WAV_RATE, invalid};
use crate::upstream;

/// The rates, in Hz, at which Google's speech page shows PCM. It gives no
/// full list.
const PCM_RATES: [u32; 3] = [8_000, 16_000, 24_000];

/// The speed that asks for nothing.
const NORMAL_SPEED: f32 = 1.0;

/// The type of an audio part.
pub(super) const AUDIO: &str = "audio";

/// The JSON body of a speech request.
#[derive(Serialize)]
struct Body<'a> {
    model: &'a str,
    store: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    stream: bool,
    input: [UserInput<'a>; 1],
    response_format: ResponseFormat,
    generation_config: GenerationConfig<'a>,
}

/// The text to speak, as the user's turn.
#[derive(Serialize)]
struct UserInput<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    content: [TextPart<'a>; 1],
}

#[derive(Serialize)]
struct TextPart<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    text: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    annotations: Option<[SpeechMetadata<'a>; 1]>,
}

/// How the text is to be delivered, in words.
#[derive(Serialize)]
struct SpeechMetadata<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    style: &'a str,
}

/// The audio asked for.
#[derive(Serialize)]
struct ResponseFormat {
    #[serde(rename = "type")]
    kind: &'static str,
    mime_type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    sample_rate: Option<u32>,
}

#[derive(Serialize)]
struct GenerationConfig<'a> {
    speech_config: [VoiceConfig<'a>; 1],
}

#[derive(Serialize)]
struct VoiceConfig<'a> {
    voice: &'a str,
}

#[async_trait]
impl TtsProvider for Gemini {
    /// Synthesizes speech for one request.
    ///
    /// The body is `{"model", "store": false, "input": [{"type":
    /// "user_input", "content": [{"type": "text", "text", "annotations":
    /// [{"type": "speech_metadata", "style": <instructions>}]}]}],
    /// "response_format": {"type": "audio", "mime_type", "sample_rate"},
    /// "generation_config": {"speech_config": [{"voice"}]}}`. The annotation
    /// is sent only when the request has instructions that are not blank.
    /// WAV is asked for as `audio/wav`, at Gemini's own rate of 24000 Hz; PCM
    /// as `audio/l16` with its `sample_rate`. Gemini finds the language from
    /// the text and has no field for it, so a language is not sent and the
    /// speech lists it as ignored.
    ///
    /// The audio is the base64 of the last audio part of the answer.
    ///
    /// # Errors
    ///
    /// Each of these is returned before anything is sent: an
    /// `UnsupportedCapability` refusal for a voice that is not one of the
    /// model's, when the model is one of Gemini's two speech models, for any
    /// output but WAV and PCM, and for a speed other than 1.0; and an
    /// `UnsupportedFormat` refusal for PCM at a rate other than 8000, 16000
    /// or 24000 Hz. Returns `Auth` when the key is empty or cannot be sent as
    /// a header, `Timeout` or `Transport` when no answer arrives, the error
    /// for the status when Google rejects the request, and `Upstream` when
    /// the interaction did not complete. Returns `InvalidResponse` when a
    /// successful answer is not an interaction, has no audio part, holds
    /// audio that is not base64 or is empty, when WAV was asked for and the
    /// audio is not a WAV file, and when PCM was asked for and the audio is
    /// one.
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        voices::check(&request.model, &request.voice)?;
        let response_format = response_format(request.format)?;
        refuse_a_speed(request.speed)?;
        let json = body_of(&request, response_format, false)?;
        let answer = self.send(json).await?;
        let (audio, tokens) = audio_of(answer.status, &answer.body, request.format)?;
        Ok(Speech {
            provider_requests: Vec::new(),
            audio,
            format: request.format,
            ignored: ignored(&request),
            tokens,
        })
    }

    /// Synthesizes speech and gives the audio as it is made, as WAV or PCM:
    /// the body of [`synthesize`](Self::synthesize) with `"stream": true`,
    /// whose answer is events that hold the audio. For WAV the raw PCM is
    /// asked for, at 24000 Hz, and the header is written here. The tokens
    /// come with the last event.
    ///
    /// Google's speech page names 8000 and 16000 Hz too, but Google refused
    /// 16000 Hz with a 400 in the live run of 2026-12-24.
    ///
    /// # Errors
    ///
    /// Those of [`synthesize`](Self::synthesize) that are known when the
    /// headers of the answer arrive, and an `UnsupportedFormat` refusal for
    /// PCM at any rate but 24000 Hz, before anything is sent. The audio gives the error of an `error`
    /// event, `Upstream` when the interaction did not complete, `Transport`
    /// when the answer ends before it did, and `InvalidResponse` when an
    /// event cannot be read, when there is no audio or it has another sample
    /// rate, and when a WAV file comes in place of raw PCM.
    async fn stream(&self, request: TtsRequest) -> Result<SpeechStream, ProviderError> {
        voices::check(&request.model, &request.voice)?;
        let asked = match request.format {
            AudioFormat::Pcm16 { sample_rate } if sample_rate != WAV_RATE => {
                return Err(ProviderError::refused(
                    ErrorKind::UnsupportedFormat,
                    Refusal::Other("this provider streams PCM at 24000 Hz only"),
                ));
            }
            AudioFormat::Wav => AudioFormat::Pcm16 {
                sample_rate: WAV_RATE,
            },
            other => other,
        };
        let response_format = response_format(asked)?;
        refuse_a_speed(request.speed)?;
        let json = body_of(&request, response_format, true)?;
        let answer = self.open(self.interact(json)).await?;
        if upstream::says_json(answer.headers()) {
            return Err(invalid(
                "the provider answered a speech request with JSON, not audio",
            ));
        }
        let reader = Deltas {
            credential: self.context.credential.clone(),
            sample_rate: WAV_RATE,
            tokens: None,
        };
        Ok(SpeechStream {
            format: request.format,
            ignored: ignored(&request),
            provider_requests: Vec::new(),
            as_made: true,
            audio: Box::new(EventAudio::new(answer, reader, request.format)),
        })
    }

    /// Lists the voices of `model`: Gemini's 30 prebuilt voices for each of
    /// its two speech models, with no language, and none for any other
    /// model. No request is sent.
    ///
    /// # Errors
    ///
    /// None: the list is fixed in code.
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(voices::of(model))
    }
}

/// The fields `request` sets that Gemini has no field for.
fn ignored(request: &TtsRequest) -> Vec<TtsField> {
    let language = request.language.is_some();
    language.then_some(TtsField::Language).into_iter().collect()
}

/// The JSON body of a speech request for `request`, which asks for audio
/// as `response_format` says. Instructions that are not blank are sent as
/// the style of the text. With `stream` the answer is events.
///
/// # Errors
///
/// Returns an `InvalidRequest` error, with fixed text, when the body cannot
/// be written.
fn body_of(
    request: &TtsRequest,
    response_format: ResponseFormat,
    stream: bool,
) -> Result<Vec<u8>, ProviderError> {
    let style = request
        .instructions
        .as_deref()
        .filter(|style| !style.trim().is_empty());
    let body = Body {
        model: &request.model,
        store: false,
        stream,
        input: [UserInput {
            kind: "user_input",
            content: [TextPart {
                kind: "text",
                text: &request.input,
                annotations: style.map(|style| {
                    [SpeechMetadata {
                        kind: "speech_metadata",
                        style,
                    }]
                }),
            }],
        }],
        response_format,
        generation_config: GenerationConfig {
            speech_config: [VoiceConfig {
                voice: &request.voice,
            }],
        },
    };
    serde_json::to_vec(&body).map_err(|_| {
        ProviderError::new(
            ErrorKind::InvalidRequest,
            "the request to the provider could not be written",
        )
    })
}

/// What a request asks of Gemini for audio in `format`.
///
/// # Errors
///
/// Returns an `UnsupportedFormat` refusal for PCM at a rate Google does not
/// show, and an `UnsupportedCapability` refusal for any format but WAV and
/// PCM.
fn response_format(format: AudioFormat) -> Result<ResponseFormat, ProviderError> {
    let asked = |mime_type, sample_rate| ResponseFormat {
        kind: AUDIO,
        mime_type,
        sample_rate,
    };
    match format {
        AudioFormat::Wav => Ok(asked("audio/wav", None)),
        AudioFormat::Pcm16 { sample_rate } if PCM_RATES.contains(&sample_rate) => {
            Ok(asked("audio/l16", Some(sample_rate)))
        }
        AudioFormat::Pcm16 { .. } => Err(ProviderError::refused(
            ErrorKind::UnsupportedFormat,
            Refusal::Other("this provider returns PCM at 8000, 16000 or 24000 Hz only"),
        )),
        AudioFormat::Mp3
        | AudioFormat::Opus
        | AudioFormat::Flac
        | AudioFormat::Ogg
        | AudioFormat::Webm
        | AudioFormat::M4a => Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::Other("this provider returns WAV and raw PCM only"),
        )),
    }
}

/// Refuses a speed: Gemini has no field for one.
///
/// # Errors
///
/// Returns an `UnsupportedCapability` refusal for any speed but 1.0, which
/// asks for the normal pace.
fn refuse_a_speed(speed: Option<f32>) -> Result<(), ProviderError> {
    match speed {
        Some(speed) if speed != NORMAL_SPEED => Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::Other("this provider has no speaking speed; send 1.0 or none"),
        )),
        Some(_) | None => Ok(()),
    }
}

/// The audio of a successful answer, `body`, to a request for `format`: the
/// base64 of the last audio part of what the model produced, decoded; and the
/// tokens of the answer's `usage`, when it has one.
///
/// # Errors
///
/// Returns the errors of [`interaction::outputs`], and an `InvalidResponse`
/// error, with fixed text, when there is no audio part with data, the data
/// is not base64 or decodes to nothing, `format` is WAV and the audio does
/// not start as a WAV file, or `format` is PCM and it does.
fn audio_of(
    status: u16,
    body: &[u8],
    format: AudioFormat,
) -> Result<(Bytes, Option<Tokens>), ProviderError> {
    let read = interaction::outputs(status, body, Way::Speech)?;
    let data = read
        .parts
        .iter()
        .rev()
        .filter(|part| part.kind == AUDIO)
        .find_map(|part| part.data.as_ref().map(interaction::Borrowed::as_str))
        .ok_or_else(|| invalid_response(status, "the provider's speech answer has no audio"))?;
    let audio = STANDARD.decode(data).map_err(|_| {
        invalid_response(
            status,
            "the provider's speech answer holds audio that is not base64",
        )
    })?;
    let wav = audio.starts_with(b"RIFF") && audio.get(8..12) == Some(b"WAVE".as_slice());
    let problem = match format {
        _ if audio.is_empty() => Some("the provider's speech answer has no audio"),
        AudioFormat::Wav if !wav => {
            Some("the provider's answer to a request for WAV is not a WAV file")
        }
        AudioFormat::Pcm16 { .. } if wav => {
            Some("the provider's answer to a request for raw PCM is a WAV file")
        }
        _ => None,
    };
    match problem {
        Some(message) => Err(invalid_response(status, message)),
        None => Ok((Bytes::from(audio), read.tokens)),
    }
}
