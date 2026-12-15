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
//!   gave, `null` when it gave none; the language is passed on as the
//!   provider wrote it, which may be a code (`en`) or a name (`English`).
//!   `segments` is there when `segment` was asked for or no granularity
//!   was, each as `{"id", "start", "end", "text"}`; `words` is there when
//!   `word` was asked for, each as `{"word", "start", "end"}`. OpenAI's
//!   other segment fields (`seek`, `tokens`, `temperature`, `avg_logprob`,
//!   `compression_ratio`, `no_speech_prob`) are not given, because a
//!   provider's adapter does not keep them.
//!
//! Every answer, success or error, carries the routing headers
//! ([`headers`]). Every error answer is in the OpenAI
//! shape, with a fixed message ([`error`](crate::error)). A request whose
//! form or model is wrong gets its error before any provider is called.

mod form;

use axum::Json;
use axum::extract::multipart::MultipartRejection;
use axum::extract::{Multipart, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use speakmux_core::config::ChainKind;
use speakmux_core::routing::time::RandomJitter;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{SttRequest, Transcript};

use self::form::{ResponseFormat, Upload};
use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::{headers, model};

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
    let chain = match model::chain(&state, &upload.model, ChainKind::Stt) {
        Ok(chain) => chain,
        Err(error) => return error.into_response(),
    };
    let request = SttRequest {
        model: upload.model.clone(),
        audio: upload.audio.clone(),
        language: upload.language.clone(),
        prompt: upload.prompt.clone(),
        detail: upload.detail(),
    };
    match chain.transcribe(request, &RandomJitter).await {
        Ok(routed) => headers::answered(answer(&upload, &routed.value), &routed),
        Err(error) => headers::tried(failed(&error).into_response(), error.attempts()),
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
        ResponseFormat::VerboseJson => Json(verbose(upload, transcript)).into_response(),
    }
}

/// The `verbose_json` body of `transcript`.
fn verbose(upload: &Upload, transcript: &Transcript) -> Value {
    let mut body = json!({
        "task": "transcribe",
        "language": transcript.language,
        "duration": transcript.duration_seconds,
        "text": transcript.text,
    });
    if upload.segments {
        let segments: Vec<Value> = transcript
            .segments
            .iter()
            .enumerate()
            .map(|(id, segment)| {
                json!({
                    "id": id,
                    "start": segment.start,
                    "end": segment.end,
                    "text": segment.text,
                })
            })
            .collect();
        body["segments"] = Value::from(segments);
    }
    if upload.words {
        let words: Vec<Value> = transcript
            .words
            .iter()
            .map(|word| json!({ "word": word.word, "start": word.start, "end": word.end }))
            .collect();
        body["words"] = Value::from(words);
    }
    body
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
