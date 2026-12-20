//! `POST /v1/audio/speech`: text to speech, as the OpenAI API takes it.
//!
//! # The request
//!
//! A JSON object, sent as `application/json`, with these fields:
//!
//! | Field | Required | What it is |
//! | --- | --- | --- |
//! | `model` | yes | A text-to-speech chain, or `provider/model` served on the text-to-speech side |
//! | `input` | yes, not only whitespace | The text to speak |
//! | `voice` | yes, not only whitespace | The provider's own voice, passed on as written; a string, or an object `{"id": "<voice>"}` as the OpenAI API writes a custom voice, whose id is passed on |
//! | `response_format` | no | `wav`, `mp3`, `opus`, `flac` or `pcm`, as with OpenAI, and also `ogg`, `webm` and `m4a`; `[server] default_speech_format` when absent |
//! | `speed` | no | A number from 0.25 to 4.0, passed on to the provider |
//! | `language` | no | A language code, handed to the provider's adapter: a field of the gateway, not of OpenAI. When the adapter has no place for it, the answer says so in `X-Speakmux-Ignored` |
//! | `instructions` | no | How to speak the text, passed on to a target that takes instructions; a target that does not is not sent them, and the answer says so in `X-Speakmux-Ignored` |
//! | `stream_format` | no | Only `audio`, which is what the answer is; `sse` is refused |
//!
//! `pcm` is 16-bit mono PCM at 24000 Hz, as with OpenAI. OpenAI's `aac` is
//! refused with `unsupported_format`: the gateway has no AAC format. When
//! `response_format` is absent the format is `default_speech_format` (WAV
//! by default), not OpenAI's MP3, which many providers cannot give. A field
//! that is `null` counts as absent, an empty `language` or `instructions`
//! counts as not sent,
//! and any other field is skipped, as OpenAI skips fields it does not know.
//!
//! # The answer
//!
//! The audio itself, with the media type of its format as `Content-Type`
//! ([`AudioFormat::mime`](speakmux_core::speech::AudioFormat::mime)) and the
//! routing headers ([`headers`]). Text longer than a target takes is
//! spoken by that target in pieces and the audio joined, by the engine;
//! `X-Speakmux-Latency-Ms` is then the time of the pieces added up.
//!
//! A request is not refused for `instructions` or a `language` the answering
//! target cannot use, so that a client written for OpenAI still gets speech:
//! the target is not sent them, and the answer names them in
//! `X-Speakmux-Ignored` ([`headers::IGNORED`]).
//!
//! Every error answer is in the OpenAI shape, with a fixed message
//! ([`error`](crate::error)), and a request whose body or model is wrong
//! gets its error before any provider is called: a body that is not JSON,
//! not an object or sent with another `Content-Type`, and a field that is
//! missing, of the wrong type or out of range, get 400 `invalid_request`
//! naming the field; a body over `max_request_bytes` gets 413
//! `input_too_large`.

mod body;

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use speakmux_core::config::ChainKind;
use speakmux_core::routing::time::RandomJitter;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{Refusal, Speech, TtsRequest, wav_duration};

use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::usage::{Facts, note};
use crate::{headers, model, routed};

/// The path of the endpoint.
pub const SPEECH: &str = "/v1/audio/speech";

const VOICE_NOT_OFFERED: &str =
    "the voice is not offered by this model; `GET /v1/audio/voices` lists the voices";

/// Answers one speech request.
pub(crate) async fn speech(
    State(state): State<AppState>,
    body: Result<Json<Value>, JsonRejection>,
) -> Response {
    let spoken = match body::read(body, state.server().default_speech_format) {
        Ok(spoken) => spoken,
        Err(error) => return error.into_response(),
    };
    let characters = u64::try_from(spoken.input.chars().count()).ok();
    let language = spoken.language.clone();
    let facts = |audio_seconds: Option<f64>| Facts {
        side: ChainKind::Tts,
        audio_seconds,
        characters,
        language: language.clone(),
    };
    let chain = match model::chain(&state, &spoken.model, ChainKind::Tts) {
        Ok(chain) => chain,
        Err(error) => return note(routed::unrouted(&spoken.model, error), facts(None)),
    };
    let model = spoken.model.clone();
    let request = TtsRequest {
        model: spoken.model,
        input: spoken.input,
        voice: spoken.voice,
        language: spoken.language,
        format: spoken.format,
        speed: spoken.speed,
        instructions: spoken.instructions,
    };
    match chain.synthesize(request, &RandomJitter).await {
        Ok(routed) => {
            let answer = headers::ignored(audio(&routed.value), &routed.value.ignored);
            let seconds = wav_duration(&routed.value.audio).map(|length| length.as_secs_f64());
            note(routed::answered(answer, &model, &routed), facts(seconds))
        }
        Err(error) => note(
            routed::failed(chain, &model, &error, failed(&error)),
            facts(None),
        ),
    }
}

/// Whether the request ended because the gateway refused its voice.
fn unknown_voice(error: &ChainError) -> bool {
    match error {
        ChainError::Stopped { error, .. } | ChainError::Refused { error, .. } => {
            error.refusal() == Some(Refusal::UnknownVoice)
        }
        ChainError::AllFailed { .. }
        | ChainError::Exhausted { .. }
        | ChainError::Deadline { .. }
        | ChainError::WrongKind { .. } => false,
    }
}

/// The audio of `speech` with the media type of its format.
fn audio(speech: &Speech) -> Response {
    let content_type = [(header::CONTENT_TYPE, speech.format.mime())];
    (content_type, speech.audio.clone()).into_response()
}

/// The error answer of a request the chain did not answer, naming the
/// field the code is about: `input` for text over a limit,
/// `response_format` for a format the model does not give, `language` for
/// a language it does not support, and `voice` for a voice it does not
/// offer.
fn failed(error: &ChainError) -> ApiError {
    let code = Code::of_chain(error);
    if unknown_voice(error) {
        return ApiError::new(code, VOICE_NOT_OFFERED).with_param("voice");
    }
    let answer = ApiError::of(code);
    match code {
        Code::InputTooLarge => answer.with_param("input"),
        Code::UnsupportedFormat => answer.with_param("response_format"),
        Code::UnsupportedLanguage => answer.with_param("language"),
        _ => answer,
    }
}
