//! `GET /v1/audio/voices?model=<model>`: the voices a speech request to
//! `model` may name. OpenAI has no such list; the shape is the gateway's.
//!
//! For a `provider/model`, its voices:
//!
//! ```json
//! {"object": "list", "data": [
//!   {"id": "troy", "name": "Troy", "languages": ["en"]}
//! ], "aliases": ["narrator"]}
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
//! ], "aliases": ["narrator"]}
//! ```
//!
//! `aliases` holds, sorted, the names of the voice aliases of the
//! configuration that have a voice, for any language, on a target a request
//! to `model` can reach. For a chain those are its own targets and those of
//! the chains in its `languages`, while `data` has its own only. It is empty
//! when no alias applies and while `[voices]` has `enabled` off.
//!
//! The `id` of a voice, or the name of an alias, is what a request sends as
//! its `voice`. `languages` is empty when
//! the provider does not say. The lists are those the server asked the
//! providers for when it started; a target with an empty list names no
//! voices, or could not be asked, and a voice sent to it is not checked; an
//! alias without a voice for it is refused all the same. The voices of a
//! model that speaks with those made from a recording are the ones there are
//! now, not when the server started. The model of a
//! target that may not be shown is written as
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

use std::collections::BTreeSet;
use std::iter;

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use speakmux_core::config::ChainKind;
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::target::TargetId;
use speakmux_core::speech::Voice;
use speakmux_providers::cloned;
use url::form_urlencoded;

use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::headers::shown_model;
use crate::log::{self, Routing};
use crate::model::MODEL;
use crate::{model, routed};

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
        by_target(&state, chain)
    } else {
        let listed = chain.voices().into_iter();
        listed
            .flat_map(|(target, voices)| of_target(&state, target, voices))
            .collect()
    };
    let aliases = aliases(&state, &model, chain);
    let list = json!({ "object": "list", "data": data, "aliases": aliases });
    let mut response = Json(list).into_response();
    log::keep(&mut response, Routing::of(&model));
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

/// The names of the aliases a request to `model` may send, sorted, each
/// once: those of `chain`, which speaks for `model`, and of the chains its
/// `languages` names.
fn aliases<'s>(state: &'s AppState, model: &str, chain: &'s Chain) -> BTreeSet<&'s str> {
    let named = state.config().chains.get(model);
    let others = named
        .into_iter()
        .flat_map(|settings| settings.languages.iter())
        .filter_map(|(_, name)| state.chain(name));
    iter::once(chain)
        .chain(others)
        .flat_map(Chain::aliases)
        .collect()
}

/// The voices of `target`: those its provider listed at the start, or, when
/// its model speaks with voices made from a recording, those of now.
fn of_target(state: &AppState, target: &TargetId, listed: &[Voice]) -> Vec<Value> {
    let cloning = cloned::cloning(state.providers(), &target.provider);
    let admin = state
        .admin()
        .filter(|_| cloning.is_some_and(|cloning| cloning.model == target.model));
    match admin {
        Some(admin) => {
            let voices = admin.cloned_voices().of(&target.provider);
            voices.iter().map(voice).collect()
        }
        None => listed.iter().map(voice).collect(),
    }
}

/// The voices of `chain`, grouped by target.
fn by_target(state: &AppState, chain: &Chain) -> Vec<Value> {
    chain
        .voices()
        .into_iter()
        .map(|(target, voices)| {
            json!({
                "target": format!("{}/{}", target.provider, shown_model(&target.model)),
                "voices": of_target(state, target, voices),
            })
        })
        .collect()
}

fn voice(voice: &Voice) -> Value {
    json!({ "id": voice.id, "name": voice.name, "languages": voice.languages })
}
