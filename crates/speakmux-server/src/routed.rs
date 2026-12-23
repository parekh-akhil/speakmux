//! The way of a request from its model to its answer: its language and the
//! chain that runs it, both chosen by
//! [`language::choose`](speakmux_core::routing::language::choose), then the
//! routing headers ([`headers`]), the `Retry-After` and what the log keeps
//! of it ([`log`](crate::log)).

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use speakmux_core::config::{ChainKind, is_shown_name};
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::language::{Choice, Language, Named, Request, choose};
use speakmux_core::routing::trace::{Attempt, ChainError, Routed};
use tokio::time::Instant;

use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::log::{HIDDEN_LANGUAGE, Routing};
use crate::{headers, log, model};

const NO_CHAIN: &str = "the chain for the language of the request is not available";

/// A request whose model was found: the model it named, its language and
/// the chain that runs it. Every answer it gives says which language was
/// used.
pub(crate) struct Route<'r> {
    model: &'r str,
    choice: Choice<'r>,
    chain: &'r Chain,
}

impl<'r> Route<'r> {
    /// The route of `request`, which names `model` and sent the language
    /// `sent`, when it sent one.
    ///
    /// # Errors
    ///
    /// The answer to give: what [`model::chain`] returns for a model that
    /// cannot serve the request, with nothing routed, and `chain_exhausted`
    /// for a chain of `languages` the server does not hold, which the checks
    /// of the configuration rule out. That answer says the language of the
    /// request, as every answer after the choice of a language does.
    pub(crate) fn find(
        state: &'r AppState,
        model: &'r str,
        sent: Option<&'r str>,
        request: Request<'_>,
    ) -> Result<Self, Response> {
        let kind = match request {
            Request::Speech(_) => ChainKind::Tts,
            Request::Transcription => ChainKind::Stt,
        };
        let named = model::chain(state, model, kind).map_err(|error| unrouted(model, error))?;
        let config = state.config();
        let settings = match config.chains.get(model) {
            Some(chain) => Named::Chain(model, chain),
            None => Named::Direct(model),
        };
        let choice = choose(settings, sent, request, &config.language, |name| {
            config.chains.get(name)
        });
        let chain = if choice.chain == model {
            named
        } else if let Some(chosen) = state.chain(choice.chain) {
            chosen
        } else {
            let answer = not_built(choice.chain).into_response();
            return Err(said(model, &choice, answer, &[]));
        };
        Ok(Self {
            model,
            choice,
            chain,
        })
    }

    /// The chain that runs the request.
    pub(crate) fn chain(&self) -> &'r Chain {
        self.chain
    }

    /// The language of the request, when it is known.
    pub(crate) fn language(&self) -> Option<Language<'r>> {
        self.choice.language
    }

    /// The voice of a request that names none.
    pub(crate) fn default_voice(&self) -> Option<&'r str> {
        self.choice.default_voice
    }

    /// `response`, the answer a target of the chain gave, with its routing
    /// headers.
    pub(crate) fn answered<T>(&self, response: Response, routed: &Routed<T>) -> Response {
        self.said(headers::answered(response, routed), &routed.attempts)
    }

    /// `answer`, the error answer of a request the chain did not answer,
    /// `error` being how the chain ended: with the attempts header and, on
    /// 429 and 503, `Retry-After` when the chain knows when a target cooling
    /// down for quota is called again ([`Chain::quota_cooldown_end`]), in
    /// whole seconds rounded up. Without such a target the header is left
    /// out.
    pub(crate) fn failed(&self, error: &ChainError, answer: ApiError) -> Response {
        let mut response = headers::tried(answer.into_response(), error.attempts());
        let status = response.status();
        if status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE {
            let now = Instant::now();
            if let Some(until) = self.chain.quota_cooldown_end(now) {
                let wait = until.saturating_duration_since(now);
                let seconds = wait.as_secs() + u64::from(wait.subsec_nanos() > 0);
                response
                    .headers_mut()
                    .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
            }
        }
        self.said(response, error.attempts())
    }

    /// `answer`, the error answer of a request that was not given to its
    /// chain: nothing was tried.
    pub(crate) fn refused(&self, answer: ApiError) -> Response {
        self.said(answer.into_response(), &[])
    }

    /// What the log keeps of the route, with nothing tried.
    pub(crate) fn untried(&self) -> Routing {
        routing(self.model, &self.choice, &[])
    }

    /// `response` with the language of the request and what the log keeps
    /// of its route; see [`said`].
    fn said(&self, response: Response, attempts: &[Attempt]) -> Response {
        said(self.model, &self.choice, response, attempts)
    }
}

/// `response` with the language of a request that named `model` and was
/// routed by `choice` in its header, when it may be shown, and, for the log,
/// what the request was routed to: there a known language that may not be
/// shown is [`HIDDEN_LANGUAGE`].
fn said(model: &str, choice: &Choice<'_>, response: Response, attempts: &[Attempt]) -> Response {
    let shown = choice.language.and_then(|language| language.shown());
    let mut response = headers::language(response, shown);
    log::keep(&mut response, routing(model, choice, attempts));
    response
}

/// What the log keeps of a request that named `model` and was routed by
/// `choice`.
fn routing(model: &str, choice: &Choice<'_>, attempts: &[Attempt]) -> Routing {
    let known = choice.language;
    let shown = known.and_then(|language| language.shown());
    Routing {
        model: model.to_owned(),
        language: known.map(|_| shown.unwrap_or(HIDDEN_LANGUAGE).to_owned()),
        chain: (choice.chain != model).then(|| choice.chain.to_owned()),
        attempts: attempts.to_vec(),
    }
}

/// The answer when the configuration names a chain, `name`, that was not
/// built. That is a fault of the gateway and not of the request, so the
/// answer does not name a field and the log says which chain.
fn not_built(name: &str) -> ApiError {
    let chain = if is_shown_name(name) {
        name
    } else {
        headers::HIDDEN_MODEL
    };
    tracing::error!(chain, "a chain named in `languages` was not built");
    ApiError::new(Code::ChainExhausted, NO_CHAIN)
}

/// `answer`, the error answer of a request that named `model` and has no
/// route: nothing was tried.
pub(crate) fn unrouted(model: &str, answer: ApiError) -> Response {
    let mut response = answer.into_response();
    log::keep(&mut response, Routing::of(model));
    response
}

#[cfg(test)]
#[path = "routed_tests.rs"]
mod tests;
