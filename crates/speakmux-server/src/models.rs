//! `GET /v1/models` and `GET /v1/models/{model}`: what a request may name
//! as its `model`, in the shape of the OpenAI API.
//!
//! ```json
//! {"object": "list", "data": [
//!   {"id": "default-stt", "object": "model", "created": 1765756800,
//!    "owned_by": "speakmux", "speakmux": {"kinds": ["stt"]}}
//! ]}
//! ```
//!
//! The list holds every chain of the configuration, in the order of their
//! names, then every voice agent and then every `provider/model` the gateway serves directly, in the
//! order of those names. Nothing is asked of a provider.
//!
//! - `owned_by` is `speakmux` for a chain or an agent, and the name of the provider
//!   entry for a `provider/model`.
//! - `created` is when the server started, in seconds since 1970: the set
//!   of models is fixed then, and no provider says when a model was made.
//! - `speakmux` is a field of the gateway, not of OpenAI: `kinds` lists what
//!   the model serves: `stt` (speech to text), `tts` (text to speech) or both,
//!   and `agent` for a voice agent. OpenAI's clients pass over fields they do
//!   not know.
//!
//! A name that may not be shown, because it could be a
//! key written where a model belongs, is left out of the list and not found
//! by the second endpoint. A request may still name it as its model.
//!
//! `GET /v1/models/{model}` gives the one entry. The model may hold `/`, as
//! written or as `%2F`. One that is not in the list gets 404
//! `model_not_found`.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use speakmux_core::config::ChainKind;

use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::log::{self, Routing};
use crate::model::MODEL;

/// The path of the list.
pub const MODELS: &str = "/v1/models";

/// The path of one model, as the router matches it: to its end, since a
/// model may hold `/`.
pub(crate) const ONE_MODEL: &str = "/v1/models/{*model}";

/// The owner of a chain.
const GATEWAY: &str = "speakmux";

/// The kind of a voice agent, which is no side of speech but both.
const AGENT: &str = "agent";

/// One entry of the list.
struct Entry<'s> {
    id: &'s str,
    owner: &'s str,
    kinds: Vec<&'static str>,
}

impl Entry<'_> {
    fn json(&self, created: u64) -> Value {
        json!({
            "id": self.id,
            "object": "model",
            "created": created,
            "owned_by": self.owner,
            "speakmux": { "kinds": self.kinds },
        })
    }
}

/// Every model that may be shown, in the order of the list.
fn entries(state: &AppState) -> impl Iterator<Item = Entry<'_>> {
    let chains = state.chains().map(|(id, chain)| Entry {
        id,
        owner: GATEWAY,
        kinds: vec![chain.kind().name()],
    });
    let direct = state.directs().map(|(id, direct)| Entry {
        id,
        owner: id.split_once('/').map_or(id, |(provider, _)| provider),
        kinds: [ChainKind::Stt, ChainKind::Tts]
            .into_iter()
            .filter(|kind| direct.get(*kind).is_some())
            .map(ChainKind::name)
            .collect(),
    });
    let agents = state.agents().map(|id| Entry {
        id,
        owner: GATEWAY,
        kinds: vec![AGENT],
    });
    chains
        .chain(agents)
        .chain(direct)
        .filter(|entry| state.shows(entry.id))
}

/// Answers `GET /v1/models`.
pub(crate) async fn list(State(state): State<AppState>) -> Json<Value> {
    let data: Vec<Value> = entries(&state)
        .map(|entry| entry.json(state.started()))
        .collect();
    Json(json!({ "object": "list", "data": data }))
}

/// Answers `GET /v1/models/{model}`.
pub(crate) async fn one(
    State(state): State<AppState>,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    // The path is refused when it is not UTF-8, which no model is.
    let entry = path
        .ok()
        .and_then(|Path(model)| entries(&state).find(|entry| entry.id == model));
    // The log gets no model here: an unknown path may hold anything.
    let Some(entry) = entry else {
        return ApiError::of(Code::ModelNotFound)
            .with_param(MODEL)
            .into_response();
    };
    let mut response = Json(entry.json(state.started())).into_response();
    log::keep(&mut response, Routing::of(entry.id));
    response
}

/// The time now in whole seconds since 1970, 0 for a clock set before that.
pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}
