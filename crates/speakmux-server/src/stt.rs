//! `POST /v1/audio/transcriptions`: speech to text, as the OpenAI API takes
//! it.
//!
//! # The request
//!
//! A `multipart/form-data` body with these parts:
//!
//! | Part | Required | What it is |
//! | --- | --- | --- |
//! | `file` | yes, exactly one, not empty | The audio |
//! | `model` | yes | A speech-to-text chain, or `provider/model` served on the speech-to-text side |
//! | `language` | no | A language code, passed on to the provider |
//! | `prompt` | no | Text that guides the transcription, passed on to the provider |
//! | `response_format` | no | `json` (the default), `text` or `verbose_json` |
//! | `timestamp_granularities[]` | no, any number | `word` and `segment`; only with `verbose_json` |
//! | `temperature` | no | Accepted and not used: it is not passed on |
//!
//! An empty `language` or `prompt` counts as not sent. Any other part is
//! skipped, as OpenAI skips parts it does not know.
//!
//! The audio format is taken from the extension of the `file` part's file
//! name, in any case, by the names of
//! [`AudioFormat::from_manifest_name`](speakmux_core::speech::AudioFormat::from_manifest_name)
//! (so `.mpga`, `.mpeg`, `.mp4` and `.m4a` are understood); when the name
//! has no extension the gateway knows, from the part's content type, which
//! must be the media type of a format or one of its common aliases, such as
//! `audio/x-wav` or `audio/x-m4a`
//! ([`AudioFormat::from_media_type`](speakmux_core::speech::AudioFormat::from_media_type)).
//!
//! # The answer
//!
//! - `json`: `{"text": "..."}`.
//! - `text`: the text alone, `text/plain; charset=utf-8`.
//! - `verbose_json`: `{"task": "transcribe", "language", "duration", "text",
//!   "segments", "words"}`. `language` and `duration` are what the provider
//!   gave, `null` when it gave none. A language the provider wrote as a
//!   full name is lower-cased as OpenAI writes it (`English` becomes
//!   `english`, `Lao` becomes `lao`); a code (`en`) is passed on as given. `segments` is there
//!   when `segment` was asked for or no granularity was, each with every
//!   field of OpenAI's shape: `{"id", "seek", "start", "end", "text",
//!   "tokens", "temperature", "avg_logprob", "compression_ratio",
//!   "no_speech_prob"}`, each field the provider did not give being `null`.
//!   `words` is there when `word` was asked for, each as `{"word", "start",
//!   "end"}`. Nothing is made up: a value is the provider's or `null`.
//!
//! Every answer, success or error, carries the routing headers
//! ([`headers`](crate::headers)). Every error answer is in the OpenAI
//! shape, with a fixed message ([`error`](crate::error)). A request whose
//! form or model is wrong gets its error before any provider is called.

mod form;
mod verbose;

use axum::Json;
use axum::extract::multipart::MultipartRejection;
use axum::extract::{Multipart, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use speakmux_core::config::ChainKind;
use speakmux_core::routing::time::RandomJitter;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{SttRequest, Transcript, wav_duration};

use self::form::{ResponseFormat, Upload};
use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::usage::{Facts, note};
use crate::{model, routed};

/// The path of the endpoint.
pub const TRANSCRIPTIONS: &str = "/v1/audio/transcriptions";

/// Answers one transcription request.
pub(crate) async fn transcriptions(
    State(state): State<AppState>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let upload = match form::read(multipart).await {
        Ok(upload) => upload,
        Err(error) => return error.into_response(),
    };
    let uploaded_seconds = wav_duration(&upload.audio.bytes).map(|length| length.as_secs_f64());
    let facts = |transcript: Option<&Transcript>| Facts {
        side: ChainKind::Stt,
        audio_seconds: transcript
            .and_then(|transcript| transcript.duration_seconds)
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .or(uploaded_seconds),
        characters: None,
        language: upload
            .language
            .clone()
            .or_else(|| transcript.and_then(|transcript| transcript.language.clone())),
    };
    let chain = match model::chain(&state, &upload.model, ChainKind::Stt) {
        Ok(chain) => chain,
        Err(error) => return note(routed::unrouted(&upload.model, error), facts(None)),
    };
    let request = SttRequest {
        model: upload.model.clone(),
        audio: upload.audio.clone(),
        language: upload.language.clone(),
        prompt: upload.prompt.clone(),
        detail: upload.detail(),
    };
    match chain.transcribe(request, &RandomJitter).await {
        Ok(routed) => note(
            routed::answered(answer(&upload, &routed.value), &upload.model, &routed),
            facts(Some(&routed.value)),
        ),
        Err(error) => note(
            routed::failed(chain, &upload.model, &error, failed(&error)),
            facts(None),
        ),
    }
}

/// The answer in the shape `upload` asked for.
fn answer(upload: &Upload, transcript: &Transcript) -> Response {
    match upload.format {
        ResponseFormat::Json => Json(json!({ "text": transcript.text })).into_response(),
        ResponseFormat::Text => (
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            transcript.text.clone(),
        )
            .into_response(),
        ResponseFormat::VerboseJson => {
            Json(verbose::body(transcript, upload.segments, upload.words)).into_response()
        }
    }
}

/// The error answer of a request the chain did not answer, naming the
/// field the code is about: `file` for a clip over a limit or in a format
/// the model does not take, `language` for a language it does not
/// support.
fn failed(error: &ChainError) -> ApiError {
    let code = Code::of_chain(error);
    let answer = ApiError::of(code);
    match code {
        Code::InputTooLarge | Code::UnsupportedFormat => answer.with_param("file"),
        Code::UnsupportedLanguage => answer.with_param("language"),
        _ => answer,
    }
}
