//! `GET /v1/audio/voices?model=<model>`: the voices a speech request to
//! `model` may name. OpenAI has no such list; the shape is the gateway's.
//!
//! For a `provider/model`, its voices:
//!
//! ```json
//! {"object": "list", "data": [
//!   {"id": "troy", "name": "Troy", "languages": ["en"]}
//! ]}
//! ```
//!
//! For a text-to-speech chain, the voices of each of its targets, in the
//! order of its steps, each target once:
//!
//! ```json
//! {"object": "list", "data": [
//!   {"target": "groq/canopylabs/orpheus-v1-english", "voices": [
//!     {"id": "troy", "name": "Troy", "languages": ["en"]}
//!   ]}
//! ]}
//! ```
//!
//! `id` is what a request sends as its `voice`. `languages` is empty when
//! the provider does not say. The lists are those the server asked the
//! providers for when it started; a target with an empty list names no
//! voices, or could not be asked, and its voice is not checked. The model of
//! a target that may not be shown is written as
//! [`HIDDEN_MODEL`](crate::headers::HIDDEN_MODEL).
//!
//! # Errors
//!
//! - 400 `invalid_request` without a `model`, with an empty one or with two;
//! - 404 `model_not_found` for a model the gateway does not serve;
//! - 400 `chain_kind_mismatch` for a chain or a `provider/model` that serves
//!   speech to text only.
//!
//! Each names `model` as its param.

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use speakmux_core::config::ChainKind;
use speakmux_core::routing::chain::Chain;
use speakmux_core::speech::Voice;
use url::form_urlencoded;

use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::headers::shown_model;
use crate::model::MODEL;
use crate::{log, model, routed};

/// The path of the endpoint.
pub const VOICES: &str = "/v1/audio/voices";

const ONE_MODEL: &str = "the query must name one `model`, as in `?model=provider/model`";
const NO_VOICES: &str = "`model` serves speech to text, which has no voices";

/// Answers `GET /v1/audio/voices`.
pub(crate) async fn voices(State(state): State<AppState>, RawQuery(query): RawQuery) -> Response {
    let Some(model) = named(query.as_deref().unwrap_or_default()) else {
        return ApiError::new(Code::InvalidRequest, ONE_MODEL)
            .with_param(MODEL)
            .into_response();
    };
    let chain = match speaking(&state, &model) {
        Ok(chain) => chain,
        Err(error) => return routed::unrouted(&model, error),
    };
    let data = if state.chain(&model).is_some() {
        by_target(chain)
    } else {
        let listed = chain.voices().into_iter().flat_map(|(_, voices)| voices);
        listed.map(voice).collect()
    };
    let mut response = Json(json!({ "object": "list", "data": data })).into_response();
    log::keep(&mut response, &model, &[]);
    response
}

/// The one `model` of the query; `None` when there is none, it is empty or
/// there are more.
fn named(query: &str) -> Option<String> {
    let mut models = form_urlencoded::parse(query.as_bytes())
        .filter(|(name, _)| name == MODEL)
        .map(|(_, value)| value.into_owned());
    let model = models.next().filter(|model| !model.is_empty())?;
    models.next().is_none().then_some(model)
}

/// The chain that speaks for `model`.
///
/// # Errors
///
/// What [`model::chain`] returns, except that a `provider/model` served for
/// speech to text only is `chain_kind_mismatch`, as a chain is.
fn speaking<'s>(state: &'s AppState, model: &str) -> Result<&'s Chain, ApiError> {
    model::chain(state, model, ChainKind::Tts).map_err(|error| {
        if model::chain(state, model, ChainKind::Stt).is_ok() {
            ApiError::new(Code::ChainKindMismatch, NO_VOICES).with_param(MODEL)
        } else {
            error
        }
    })
}

/// The voices of `chain`, grouped by target.
fn by_target(chain: &Chain) -> Vec<Value> {
    chain
        .voices()
        .into_iter()
        .map(|(target, voices)| {
            json!({
                "target": format!("{}/{}", target.provider, shown_model(&target.model)),
                "voices": voices.iter().map(voice).collect::<Vec<_>>(),
            })
        })
        .collect()
}

fn voice(voice: &Voice) -> Value {
    json!({ "id": voice.id, "name": voice.name, "languages": voice.languages })
}
