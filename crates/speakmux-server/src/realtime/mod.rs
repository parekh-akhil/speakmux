//! `GET /v1/realtime?intent=transcription`: a live transcription over a
//! WebSocket, as OpenAI's Realtime API takes one.
//!
//! # Opening one
//!
//! The request is that of a WebSocket, with the gateway key in
//! `Authorization`. It is refused before the upgrade, with an error answer
//! as any other: while `[streaming]` is off, without `intent=transcription`,
//! from a page of another site (`own_origin`) and while `max_sessions` are
//! open.
//!
//! # What a client sends
//!
//! | Message | What it does |
//! | --- | --- |
//! | `session.update` | Names the `model` (a chain or `provider/model`), the language, prompt, rate and turn detection, once (`settings.rs`) |
//! | `input_audio_buffer.append` | `audio`: base64 of mono PCM, signed 16-bit little-endian |
//! | `input_audio_buffer.commit` | Ends the phrase |
//!
//! # What the gateway sends
//!
//! | Event | When |
//! | --- | --- |
//! | `session.created` | At once |
//! | `session.updated` | A provider has opened its session, or another one goes on with it; `speakmux` says which |
//! | `input_audio_buffer.speech_started` | Someone began to speak, from a provider that says so |
//! | `speakmux.transcript.partial` | The words so far, which may still change |
//! | `conversation.item.input_audio_transcription.delta` | More words that will not change |
//! | `input_audio_buffer.committed` | A phrase was ended, by the client or by a silence |
//! | `conversation.item.input_audio_transcription.completed` | All words of a phrase; `speakmux` holds their times |
//! | `error` | Something the client sent could not be used, or the session ends |
//!
//! # How it ends
//!
//! The client closes it. Or the gateway does, after the last words, when no
//! provider goes on, at `max_session_seconds`, after `client_idle_seconds`
//! without audio and when it stops. The row and the line of the request are
//! written then ([`log`](crate::log)).

mod asked;
mod items;
mod places;
mod session;
mod settings;
mod sides;
mod voice;

use axum::Extension;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::{RawQuery, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};

pub(crate) use self::places::{Place, Places};
use crate::app::AppState;
use crate::ending::Ending;
use crate::error::{ApiError, Code};
use crate::host::own_origin;
use crate::listen::Lifetime;

/// The path of the endpoint.
pub const REALTIME: &str = "/v1/realtime";

const OFF: &str = "live transcription is not available: `[streaming]` is off on this gateway";
const INTENT: &str = "`intent` must be `transcription`: this gateway has no other live sessions";
const NO_SOCKET: &str = "this endpoint is a WebSocket: open it with a WebSocket client";

/// Opens a live transcription.
pub(crate) async fn realtime(
    state: State<AppState>,
    lifetime: Option<Extension<Lifetime>>,
    query: RawQuery,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    open(state, lifetime, query, headers, upgrade, false)
}

/// Opens one for the page of the gateway, whose admin session stands in for
/// a key. `session.updated` then says what the session costs.
pub(crate) async fn playground(
    state: State<AppState>,
    lifetime: Option<Extension<Lifetime>>,
    query: RawQuery,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    open(state, lifetime, query, headers, upgrade, true)
}

fn open(
    State(state): State<AppState>,
    lifetime: Option<Extension<Lifetime>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
    playground: bool,
) -> Response {
    let place = match admitted(&state, query.as_deref(), &headers) {
        Ok(place) => place,
        Err(error) => return error.into_response(),
    };
    // Every request of a running server has a lifetime.
    let (Ok(upgrade), Some(Extension(lifetime))) = (upgrade, lifetime) else {
        return ApiError::new(Code::InvalidRequest, NO_SOCKET).into_response();
    };
    let (over, ending) = Ending::new();
    let mut response = upgrade
        .max_message_size(asked::MAX_RECEIVED)
        .max_frame_size(asked::MAX_RECEIVED)
        .on_upgrade(move |socket| async move {
            let report = session::run(socket, &state, lifetime, playground).await;
            drop(place);
            // Nobody waits only when the server stops.
            let _ = over.send(Box::new(|line| report.complete(line)));
        });
    response.extensions_mut().insert(ending);
    response
}

/// A place for a session, when this request may open one.
fn admitted(state: &AppState, query: Option<&str>, headers: &HeaderMap) -> Result<Place, ApiError> {
    if !own_origin(headers) {
        return Err(ApiError::of(Code::ForbiddenOrigin));
    }
    let streaming = &state.config().streaming;
    if !streaming.enabled {
        return Err(ApiError::new(Code::InvalidRequest, OFF));
    }
    let transcribes = url::form_urlencoded::parse(query.unwrap_or_default().as_bytes())
        .any(|(name, value)| name == "intent" && value == "transcription");
    if !transcribes {
        return Err(ApiError::new(Code::InvalidRequest, INTENT).with_param("intent"));
    }
    state
        .sessions()
        .take(streaming.max_sessions)
        .ok_or_else(|| ApiError::of(Code::TooManySessions))
}
