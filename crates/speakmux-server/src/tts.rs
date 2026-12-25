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
//! | `voice` | without a default voice; not only whitespace | The provider's own voice, passed on as written, or the name of a voice alias of the configuration, which the chain replaces by the voice of each target; a string, or an object `{"id": "<voice>"}` as the OpenAI API writes a custom voice, whose id is passed on |
//! | `response_format` | no | `wav`, `mp3`, `opus`, `flac` or `pcm`, as with OpenAI, and also `ogg`, `webm` and `m4a`; `[server] default_speech_format` when absent |
//! | `speed` | no | A number from 0.25 to 4.0, passed on to the provider |
//! | `language` | no | A language code: a field of the gateway, not of OpenAI. It chooses the chain that runs the request, when the chain named has one for it in its `languages`, and the voice of an alias, and it is handed to the provider's adapter. When the adapter has no place for it, the answer says so in `X-Speakmux-Ignored` |
//! | `instructions` | no | How to speak the text, passed on to a target that takes instructions; a target that does not is not sent them, and the answer says so in `X-Speakmux-Ignored` |
//! | `stream_format` | no | `audio` for the audio as it is made, `sse` for it in server-sent events, as with OpenAI ([Streamed speech](#streamed-speech)); the whole audio when absent |
//!
//! `pcm` is 16-bit mono PCM at 24000 Hz, as with OpenAI. OpenAI's `aac` is
//! refused with `unsupported_format`: the gateway has no AAC format. When
//! `response_format` is absent the format is `default_speech_format` (WAV
//! by default), not OpenAI's MP3, which many providers cannot give. A field
//! that is `null` counts as absent, an empty `language` or `instructions`
//! counts as not sent,
//! and any other field is skipped, as OpenAI skips fields it does not know.
//! A field written twice counts once, as the last one. The body is read as
//! it is parsed and never made into a tree of values; bodies of 5 MiB of
//! many shapes took at most about 6 times their size in memory, which is the
//! most measured (`tests/server_tts_memory.rs`). What is skipped is checked
//! for its JSON structure only.
//!
//! # What the request leaves out
//!
//! Without a `language` the language is the one found from the script of
//! `input`, else the `default_language` of the chain named, else none. It
//! chooses the chain as a sent one does. Without a `voice` the voice is the
//! `default_voice` of the chain that runs the request, else that of the chain
//! named. One rule decides all of it
//! ([`language::choose`](speakmux_core::routing::language::choose)). A
//! `provider/model` has neither default. A missing `voice` is an error only
//! when the model has no default one, so it is the last error to be found:
//! any other wrong field and a wrong `model` come first. When the request
//! ends because the default voice is not offered, the answer says that the
//! voice was the chain's `default_voice`, without naming it.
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
//! `X-Speakmux-Ignored` ([`headers::IGNORED`]). A language the client did
//! not send is not named there.
//!
//! Every error answer is in the OpenAI shape, with a fixed message
//! ([`error`](crate::error)), and a request whose body or model is wrong
//! gets its error before any provider is called: a body that is not JSON,
//! not an object or sent with another `Content-Type`, and a field that is
//! missing, of the wrong type or out of range, get 400 `invalid_request`
//! naming the field; a body over `max_request_bytes` gets 413
//! `input_too_large`.
//!
//! # Streamed speech
//!
//! With `stream_format` the answer starts at the first sound, in the form
//! asked for: the audio, or OpenAI's events `speech.audio.delta` and
//! `speech.audio.done`. Until the first sound the request is routed as any
//! other; from then on it belongs to its target, and a provider that fails
//! breaks the answer off: the audio ends without the end of the body, the
//! events with one of type `error`. `X-Speakmux-Streamed` says whether the
//! provider sends the audio while making it (`provider`) or gives finished
//! pieces (`pieces`), and `X-Speakmux-Latency-Ms` is the time to the first
//! sound. WAV has `0xFFFFFFFF` for its lengths. While `[streaming]` is off,
//! `audio` gets a whole answer and `sse` is refused.

mod body;
mod fields;

use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use speakmux_core::config::ChainKind;
use speakmux_core::routing::language::{Request, Source};
use speakmux_core::routing::stream::StreamedSpeech;
use speakmux_core::routing::time::RandomJitter;
use speakmux_core::routing::trace::{ChainError, Routed};
use speakmux_core::speech::{Refusal, Speech, TtsField, TtsRequest, wav_duration};
use speakmux_store::usage::CLIENT_CLOSED;

use self::fields::Payload;
use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::log::{Arrival, Line, Routing};
use crate::routed::Route;
use crate::streamed::StreamForm;
use crate::usage::{Facts, note};
use crate::{headers, streamed};

/// The path of the endpoint.
pub const SPEECH: &str = "/v1/audio/speech";

/// The status the log keeps for a client that left before it had an answer.
const LEFT: u16 = 499;

const VOICE_NOT_OFFERED: &str =
    "the voice is not offered by this model; `GET /v1/audio/voices` lists the voices";
const DEFAULT_VOICE: &str = "the request has no `voice`, and the `default_voice` of the chain is \
                             not offered by this model; send `voice` with one that \
                             `GET /v1/audio/voices` lists";
const FOUND_LANGUAGE: &str = "the model does not support the language that was found from the \
                              script of `input`; send `language` when the text is in another one";
const DEFAULT_LANGUAGE: &str = "the model does not support the `default_language` of the chain, \
                                which was used because no other language is known; send \
                                `language` with the language of the text";

/// Answers one speech request.
pub(crate) async fn speech(
    State(state): State<AppState>,
    Extension(arrival): Extension<Arrival>,
    body: Result<Json<Payload>, JsonRejection>,
) -> Response {
    let format = state.server().default_speech_format;
    let spoken = match body::read(body, format, state.config().streaming.enabled) {
        Ok(spoken) => spoken,
        Err(error) => return error.into_response(),
    };
    let characters = u64::try_from(spoken.input.chars().count()).ok();
    let facts = |language: Option<String>, audio_seconds: Option<f64>| Facts {
        side: ChainKind::Tts,
        live: false,
        audio_seconds,
        characters,
        language,
        tokens: None,
        prompted: false,
        provider_requests: Vec::new(),
    };
    let sent = spoken.language.as_deref();
    let text = Request::Speech(&spoken.input);
    let route = match Route::find(&state, &spoken.model, sent, text) {
        Ok(route) => route,
        Err(answer) => return note(answer, facts(spoken.language.clone(), None)),
    };
    let language = route
        .language()
        .and_then(|language| language.shown())
        .map(str::to_owned);
    let defaulted = spoken.voice.is_none();
    let default_voice = || route.default_voice().map(str::to_owned);
    let Some(voice) = spoken.voice.or_else(default_voice) else {
        return note(route.refused(body::no_voice()), facts(language, None));
    };
    let source = route.language().map(|language| language.source);
    let request = TtsRequest {
        model: spoken.model.clone(),
        input: spoken.input,
        voice,
        language: route.language().map(|language| language.code.to_owned()),
        format: spoken.format,
        speed: spoken.speed,
        instructions: spoken.instructions,
    };
    if let Some(form) = spoken.stream {
        let facts = facts(language, None);
        let waiting = Waiting::new(&state, arrival, route.untried(), facts.clone());
        let opened = route.chain().stream(request, Arc::new(RandomJitter)).await;
        waiting.answered();
        let answer = match opened {
            Ok(routed) => streamed(&route, routed, form, source),
            Err(error) => route.failed(&error, failed(&error, source, defaulted)),
        };
        return note(answer, facts);
    }
    match route.chain().synthesize(request, &RandomJitter).await {
        Ok(routed) => {
            let ignored = sent_and_ignored(&routed.value.ignored, source);
            let answer = headers::ignored(audio(&routed.value), &ignored);
            let seconds = wav_duration(&routed.value.audio).map(|length| length.as_secs_f64());
            let facts = Facts {
                tokens: routed.value.tokens,
                provider_requests: routed.value.provider_requests.clone(),
                ..facts(language, seconds)
            };
            note(route.answered(answer, &routed), facts)
        }
        Err(error) => note(
            route.failed(&error, failed(&error, source, defaulted)),
            facts(language, None),
        ),
    }
}

/// The answer that sends the speech of `routed` on in `form` while it is
/// made, with its headers.
fn streamed(
    route: &Route<'_>,
    routed: Routed<StreamedSpeech>,
    form: StreamForm,
    source: Option<Source>,
) -> Response {
    let Routed {
        value: speech,
        target,
        attempts,
        latency,
    } = routed;
    let ignored = sent_and_ignored(speech.ignored(), source);
    let how = streamed::how(&speech);
    let answer = headers::ignored(streamed::answer(speech, form), &ignored);
    let answer = headers::streamed(answer, how);
    let routed = Routed {
        value: (),
        target,
        attempts,
        latency,
    };
    route.answered(answer, &routed)
}

/// A request for streamed speech that has no answer yet. Dropped before it
/// has one, because its client left, it writes the line and the row of the
/// request.
struct Waiting<'s> {
    state: &'s AppState,
    arrival: Arrival,
    line: Option<Line>,
}

impl<'s> Waiting<'s> {
    fn new(state: &'s AppState, arrival: Arrival, routing: Routing, facts: Facts) -> Self {
        Self {
            state,
            arrival,
            line: Some(Line {
                status: StatusCode::from_u16(LEFT).unwrap_or_default(),
                code: None,
                routing: Some(routing),
                facts: Some(facts),
                streamed: None,
                live: false,
                first_ms: None,
                cut_short: Some(CLIENT_CLOSED),
            }),
        }
    }

    /// The request has an answer: the log layer writes its line.
    fn answered(mut self) {
        self.line = None;
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if let Some(line) = self.line.take() {
            self.arrival.ended(self.state, &line);
        }
    }
}

/// The fields among `ignored`, those the speech was made without, that the
/// client sent. The language is the client's only when its `source` says so.
fn sent_and_ignored(ignored: &[TtsField], source: Option<Source>) -> Vec<TtsField> {
    let sent = |field: &TtsField| match field {
        TtsField::Language => source == Some(Source::Sent),
        TtsField::Instructions => true,
    };
    ignored.iter().copied().filter(sent).collect()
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
/// offer. `source` is where the language of the request came from, and
/// `defaulted` whether the voice is the `default_voice` of the chain: a
/// client that did not send either is told so. The message never repeats
/// the voice, which may stand for an alias.
fn failed(error: &ChainError, source: Option<Source>, defaulted: bool) -> ApiError {
    let code = Code::of_chain(error);
    if unknown_voice(error) {
        let message = if defaulted {
            DEFAULT_VOICE
        } else {
            VOICE_NOT_OFFERED
        };
        return ApiError::new(code, message).with_param("voice");
    }
    let answer = ApiError::of(code);
    match code {
        Code::InputTooLarge => answer.with_param("input"),
        Code::UnsupportedFormat => answer.with_param("response_format"),
        Code::UnsupportedLanguage => match source {
            Some(Source::Found) => ApiError::new(code, FOUND_LANGUAGE),
            Some(Source::Default) => ApiError::new(code, DEFAULT_LANGUAGE),
            Some(Source::Sent) | None => answer,
        }
        .with_param("language"),
        _ => answer,
    }
}
