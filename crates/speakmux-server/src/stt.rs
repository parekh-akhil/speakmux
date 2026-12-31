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
//! | `language` | no | A language code, passed on to the provider. It also chooses the chain that runs the request, when the chain named has one for it in its `languages` |
//! | `prompt` | no | Text that guides the transcription, passed on to the provider |
//! | `response_format` | no | `json` (the default), `text` or `verbose_json` |
//! | `timestamp_granularities[]` | no, any number | `word` and `segment`; only with `verbose_json` |
//! | `stream` | no | `true` for the text as events while it is found; not with `verbose_json` |
//! | `temperature` | no | Accepted and not used: it is not passed on |
//!
//! The language of a request is the one it sends; none is found from the
//! clip. An empty `language` or `prompt` counts as not sent. Any other part is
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
//! With `stream` the answer is OpenAI's events: `transcript.text.delta` for
//! each piece of the text, then `transcript.text.done` with all of it. A
//! provider that answers only at the end gives one piece.
//! `X-Speakmux-Streamed` says which it was: `provider` or `pieces`. Until the
//! first words the request is routed as any other; from then on it belongs
//! to its target, and a provider that fails ends the events with one of type
//! `error`. While `[streaming]` is off, `stream` is refused.
//!
//! Every answer, success or error, carries the routing headers
//! ([`headers`]). Every error answer is in the OpenAI
//! shape, with a fixed message ([`error`](crate::error)). A request whose
//! form or model is wrong gets its error before any provider is called.

pub(crate) mod form;
mod verbose;

use axum::extract::multipart::MultipartRejection;
use axum::extract::{Multipart, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::json;
use speakmux_core::config::ChainKind;
use speakmux_core::routing::language::Request;
use speakmux_core::routing::time::RandomJitter;
use speakmux_core::routing::trace::{ChainError, Routed};
use speakmux_core::routing::words::StreamedTranscript;
use speakmux_core::speech::{SttRequest, Transcript, wav_duration};

use self::form::{ResponseFormat, Upload};
use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::log::Arrival;
use crate::routed::Route;
use crate::streamed::made;
use crate::usage::{Facts, note};
use crate::waiting::Waiting;
use crate::{headers, streamed_text};

/// The path of the endpoint.
pub const TRANSCRIPTIONS: &str = "/v1/audio/transcriptions";

/// Answers one transcription request.
pub(crate) async fn transcriptions(
    State(state): State<AppState>,
    Extension(arrival): Extension<Arrival>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let upload = match form::read(multipart, state.config().streaming.enabled).await {
        Ok(upload) => upload,
        Err(error) => return error.into_response(),
    };
    let uploaded_seconds = wav_duration(&upload.audio.bytes).map(|length| length.as_secs_f64());
    let prompted = upload
        .prompt
        .as_deref()
        .is_some_and(|prompt| !prompt.trim().is_empty());
    let facts = |language: Option<String>, transcript: Option<&Transcript>| Facts {
        side: ChainKind::Stt,
        live: false,
        audio_seconds: transcript
            .and_then(|transcript| transcript.duration_seconds)
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .or(uploaded_seconds),
        characters: None,
        language: language
            .or_else(|| transcript.and_then(|transcript| transcript.language.clone())),
        tokens: transcript.and_then(|transcript| transcript.tokens),
        prompted,
        provider_requests: transcript
            .map(|transcript| transcript.provider_requests.clone())
            .unwrap_or_default(),
    };
    let sent = upload.language.as_deref();
    let route = match Route::find(&state, &upload.model, sent, Request::Transcription) {
        Ok(route) => route,
        Err(answer) => return note(answer, facts(upload.language.clone(), None)),
    };
    let request = SttRequest {
        model: upload.model.clone(),
        audio: upload.audio.clone(),
        language: route.language().map(|language| language.code.to_owned()),
        prompt: upload.prompt.clone(),
        detail: upload.detail(),
    };
    let language = route
        .language()
        .and_then(|language| language.shown())
        .map(str::to_owned);
    if upload.stream {
        let facts = facts(language, None);
        let waiting = Waiting::new(&state, arrival, route.untried(), facts.clone());
        let opened = route
            .chain()
            .transcribe_stream(request, &RandomJitter)
            .await;
        waiting.answered();
        let answer = match opened {
            Ok(routed) => streamed(&route, routed, uploaded_seconds),
            Err(error) => route.failed(&error, failed(&error)),
        };
        return note(answer, facts);
    }
    match route.chain().transcribe(request, &RandomJitter).await {
        Ok(routed) => note(
            route.answered(answer(&upload, &routed.value), &routed),
            facts(language, Some(&routed.value)),
        ),
        Err(error) => note(route.failed(&error, failed(&error)), facts(language, None)),
    }
}

/// The answer that sends the transcript of `routed` on while it is found,
/// with its headers. `seconds` is the length of the clip, when it is known.
fn streamed(
    route: &Route<'_>,
    routed: Routed<StreamedTranscript>,
    seconds: Option<f64>,
) -> Response {
    let Routed {
        value: transcript,
        target,
        attempts,
        latency,
    } = routed;
    let how = made(transcript.as_made());
    let answer = headers::streamed(streamed_text::answer(transcript, seconds), how);
    let routed = Routed {
        value: (),
        target,
        attempts,
        latency,
    };
    route.answered(answer, &routed)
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
    let answer = ApiError::of_chain(error);
    match code {
        Code::InputTooLarge | Code::UnsupportedFormat => answer.with_param("file"),
        Code::UnsupportedLanguage => answer.with_param("language"),
        _ => answer,
    }
}
