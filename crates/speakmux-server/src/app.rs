//! The application: the state every request shares, the routes, and the
//! layers each request goes through.

use crate::daily_bills::OpenAiReader;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use speakmux_core::config::{Config, ConfigFiles, ServerConfig, is_shown_model, is_shown_name};
use speakmux_core::outbound::Clients;
use speakmux_core::routing::chain::{Chain, Direct, Providers};
use speakmux_providers::chat::ChatModel;
use speakmux_providers::pass_through::PassThrough;

use crate::admin::{self, Admin};
use crate::auth::{self, GatewayKeys, require_key};
use crate::billing;
use crate::body::{MAX_DRAIN_TIME, limit_length, read_whole, set_aside, unread};
use crate::error::{ApiError, Code};
use crate::headers;
use crate::host::{Gate, same_machine};
use crate::live::{Live, Reload, Switched};
use crate::log::log_request;
use crate::metrics::otlp::{Latest, Target};
use crate::metrics::{self, Door, METRICS, Metrics};
use crate::models::{self, MODELS, ONE_MODEL, unix_now};
use crate::pass_through::{PASS_THROUGH, pass_through};
use crate::realtime::{Places, REALTIME, realtime};
use crate::stt::{TRANSCRIPTIONS, transcriptions};
use crate::telemetry::{self, Telemetry};
use crate::tts::{SPEECH, speech};
use crate::usage::UsageLog;
use crate::voices::{VOICES, voices};
use crate::web;

/// The path of the health check, which needs no key.
pub const HEALTH: &str = "/health";

/// What every request of a running server shares: the chains built at
/// start, the gateway keys and the configuration. Cloning it is cheap: the
/// clones share one value.
#[derive(Clone)]
pub struct AppState(Arc<Shared>);

struct Shared {
    chains: BTreeMap<String, Chain>,
    direct: BTreeMap<String, Direct>,
    keys: Option<Arc<GatewayKeys>>,
    max_body: usize,
    /// When the state was made, in seconds since 1970.
    started: u64,
    /// The configuration the state was built from, its text and the name of
    /// its file.
    config: Arc<Config>,
    text: Arc<str>,
    file: Arc<str>,
    /// The admin API, when the gateway has a store for it.
    admin: Option<Admin>,
    /// The usage log, when the gateway has a store and `[usage]` is on.
    usage: Option<UsageLog>,
    /// How to build the next state, when the gateway may reload.
    reload: Option<Reload>,
    /// The built providers the chains call, by entry and credential.
    providers: Providers,
    /// The HTTP clients of the configuration's ways out.
    clients: Clients,
    /// The resolved admin key of `[billing.openai]`, when it is set.
    openai_reader: Option<OpenAiReader>,
    /// The live transcriptions of the running server.
    sessions: Places,
    /// The provider's own API of each entry that has pass-through on.
    passing: Passing,
    /// The language model of each voice agent.
    agents: Agents,
    /// What `[metrics]` needs, while it is on.
    metrics: Option<Counted>,
    /// The metrics of the state that serves now.
    latest: Latest,
    /// What the usage counts go by besides the configuration.
    telemetry: Telemetry,
}

/// The metrics of a state: the numbers, who may read them, and where they are
/// sent.
pub(crate) struct Counted {
    pub numbers: Metrics,
    pub door: Door,
    pub target: Option<Target>,
}

/// The provider's own API of each entry that has pass-through on, by name.
pub(crate) type Passing = BTreeMap<String, Arc<PassThrough>>;

/// The language model of each voice agent, by the name of the agent.
pub(crate) type Agents = BTreeMap<String, ChatModel>;

/// What a state is built from besides its chains: the configuration, its
/// text and the name of its file, and the admin API.
pub(crate) struct Source {
    pub config: Config,
    pub text: String,
    pub file: String,
    pub admin: Option<Admin>,
    pub usage: Option<UsageLog>,
    pub reload: Option<Reload>,
    pub providers: Providers,
    pub clients: Clients,
    pub openai_reader: Option<OpenAiReader>,
    pub sessions: Places,
    pub passing: Passing,
    pub agents: Agents,
    pub metrics: Option<Counted>,
    pub latest: Latest,
    pub telemetry: Telemetry,
}

impl AppState {
    /// A state with the configured `chains` by name, the `direct` chains by
    /// `provider/model`, the gateway `keys` (`None` while authentication is
    /// off), the configuration and the admin API of `source`, and
    /// `max_body`, `max_request_bytes` as a size this platform can hold.
    pub(crate) fn new(
        chains: BTreeMap<String, Chain>,
        direct: BTreeMap<String, Direct>,
        keys: Option<GatewayKeys>,
        source: Source,
        max_body: usize,
    ) -> Self {
        let Source {
            config,
            text,
            file,
            admin,
            usage,
            reload,
            providers,
            clients,
            openai_reader,
            sessions,
            passing,
            agents,
            metrics,
            latest,
            telemetry,
        } = source;
        Self(Arc::new(Shared {
            chains,
            direct,
            keys: keys.map(Arc::new),
            max_body,
            started: unix_now(),
            config: Arc::new(config),
            text: text.into(),
            file: file.into(),
            admin,
            usage,
            reload,
            providers,
            clients,
            openai_reader,
            sessions,
            passing,
            agents,
            metrics,
            latest,
            telemetry,
        }))
    }

    /// The resolved admin key of `[billing.openai]`, when it is set: what
    /// OpenAI's costs by day are read with.
    pub(crate) fn openai_reader(&self) -> Option<&OpenAiReader> {
        self.0.openai_reader.as_ref()
    }

    /// The provider's own API that the entry named `entry` reaches, when it
    /// has pass-through on.
    pub(crate) fn passing(&self, entry: &str) -> Option<&Arc<PassThrough>> {
        self.0.passing.get(entry)
    }

    /// What the usage counts go by besides the configuration.
    pub(crate) fn telemetry(&self) -> &Telemetry {
        &self.0.telemetry
    }

    /// The numbers of the gateway and who may read them, while `[metrics]` is
    /// on.
    pub(crate) fn metrics(&self) -> Option<(&Metrics, &metrics::Door)> {
        let counted = self.0.metrics.as_ref()?;
        Some((&counted.numbers, &counted.door))
    }

    /// Sends the metrics from now on where this state says, or nowhere: for
    /// the state that serves.
    pub(crate) fn send_metrics(&self) {
        let counted = self.0.metrics.as_ref();
        self.0
            .latest
            .set(counted.map(|counted| counted.numbers.clone()));
        if let Some(counted) = counted {
            counted.numbers.send_to(counted.target.clone());
        }
    }

    /// Sends the metrics once more, where the settings that serve now say: for
    /// whoever [`run`](crate::run)s the gateway, after its last request. It
    /// takes a few seconds at most.
    pub async fn send_last_metrics(&self) {
        if let Some(metrics) = self.0.latest.get() {
            metrics.send_last().await;
        }
    }

    /// The metrics of the state that serves now, for the state after this one.
    pub(crate) fn latest_metrics(&self) -> &Latest {
        &self.0.latest
    }

    /// Whether this is the state of a gateway, and not of a command that
    /// answers itself.
    fn counts_usage(&self) -> bool {
        let reload = self.0.reload.as_ref();
        self.admin().is_some() && reload.is_none_or(|reload| !reload.left_out.usage)
    }

    /// Makes the reports of the usage counts from now on, with the state
    /// `current` gives.
    fn report_usage(&self, current: billing::Current) {
        if self.counts_usage() {
            tokio::spawn(telemetry::run(current, self.telemetry().clone()));
        }
    }

    /// Whether `model`, what a request named, is a chain or a
    /// `provider/model` of the configuration.
    pub(crate) fn serves(&self, model: &str) -> bool {
        self.chain(model).is_some() || self.direct(model).is_some()
    }

    /// Whether a request needs a gateway key.
    pub(crate) fn asks_for_keys(&self) -> bool {
        self.0.keys.is_some()
    }

    /// How many live transcriptions are open, on this state and on those
    /// before it.
    pub(crate) fn sessions(&self) -> &Places {
        &self.0.sessions
    }

    /// The built providers the chains of this state call: what the billed
    /// cost of a call is read with, by the same key that made it.
    pub(crate) fn providers(&self) -> &Providers {
        &self.0.providers
    }

    /// The HTTP clients of the ways out of the configuration: what a call
    /// that is no request of an app leaves through.
    pub(crate) fn clients(&self) -> &Clients {
        &self.0.clients
    }

    /// The configuration the state was built from, by which the language
    /// and the chain of a request are chosen.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.0.config
    }

    /// The text of the configuration file the state was built from.
    pub(crate) fn config_text(&self) -> &str {
        &self.0.text
    }

    /// The name of the configuration file in messages.
    pub(crate) fn config_name(&self) -> &str {
        &self.0.file
    }

    /// The admin API, when the gateway has one.
    #[must_use]
    pub fn admin(&self) -> Option<&Admin> {
        self.0.admin.as_ref()
    }

    /// The usage log, when the gateway keeps one.
    #[must_use]
    pub fn usage(&self) -> Option<&UsageLog> {
        self.0.usage.as_ref()
    }

    /// The configured chain named `name`.
    #[must_use]
    pub fn chain(&self, name: &str) -> Option<&Chain> {
        self.0.chains.get(name)
    }

    /// The direct chains of `name`, a `provider/model` a request may name.
    #[must_use]
    pub fn direct(&self, name: &str) -> Option<&Direct> {
        self.0.direct.get(name)
    }

    /// The language model of the voice agent `name`.
    pub(crate) fn agent(&self, name: &str) -> Option<&ChatModel> {
        self.0.agents.get(name)
    }

    /// The names of the voice agents, in their order.
    pub(crate) fn agents(&self) -> impl Iterator<Item = &str> {
        self.0.agents.keys().map(String::as_str)
    }

    /// Every configured chain with its name, in the order of the names.
    pub(crate) fn chains(&self) -> impl Iterator<Item = (&str, &Chain)> {
        let chains = self.0.chains.iter();
        chains.map(|(name, chain)| (name.as_str(), chain))
    }

    /// Every `provider/model` served directly, in the order of the names.
    pub(crate) fn directs(&self) -> impl Iterator<Item = (&str, &Direct)> {
        let direct = self.0.direct.iter();
        direct.map(|(name, direct)| (name.as_str(), direct))
    }

    /// When the server started, in seconds since 1970.
    pub(crate) fn started(&self) -> u64 {
        self.0.started
    }

    /// The settings of `[server]`.
    #[must_use]
    pub fn server(&self) -> &ServerConfig {
        &self.0.config.server
    }

    /// How long the rest of a body nobody wants is read for, before its
    /// connection is closed: a second, or `body_read_timeout_ms` when that is
    /// shorter.
    pub(crate) fn drain_time(&self) -> Duration {
        self.server().body_read_timeout().min(MAX_DRAIN_TIME)
    }

    /// Whether `model`, what a request named as its model or what it may
    /// name, may be written in a list or a log line. A chain, an agent and the provider
    /// of a direct `provider/model` follow the rule for names
    /// ([`is_shown_name`]), and a model the rule for models
    /// ([`is_shown_model`]), as does anything the configuration does not
    /// have, which may be a key sent where a model belongs.
    pub(crate) fn shows(&self, model: &str) -> bool {
        if self.chain(model).is_some() || self.agent(model).is_some() {
            return is_shown_name(model);
        }
        match model.split_once('/') {
            Some((provider, rest)) if self.direct(model).is_some() => {
                is_shown_name(provider) && is_shown_model(rest)
            }
            _ => is_shown_model(model),
        }
    }

    /// `max_request_bytes` as a size this platform can hold.
    pub(crate) fn max_body(&self) -> usize {
        self.0.max_body
    }
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("chains", &self.0.chains.keys().collect::<Vec<_>>())
            .field("direct", &self.0.direct.keys().collect::<Vec<_>>())
            .field("keys", &self.0.keys)
            .field("server", self.server())
            .field("admin", &self.0.admin)
            .finish()
    }
}

/// The application of `state`.
///
/// When the gateway was started from a configuration file with the admin
/// API and may reload ([`Checked::reloads_with`](crate::Checked::reloads_with)),
/// each request is served by the newest state: saving settings on the web
/// page, or reloading the file, switches to a new one without a restart.
/// Otherwise `state` serves every request.
///
/// The usage log reads what providers billed with the providers of the
/// state that serves now ([`billing`](crate::billing)), and the metrics are
/// sent where that state says. The usage counts are looked at, with that state too, as
/// long as the application is there. All of it takes a running Tokio runtime.
pub fn app(state: AppState) -> Router {
    state.send_metrics();
    let file = state.admin().and_then(|admin| admin.config_path().cloned());
    match (state.0.reload.clone(), file) {
        (Some(reload), Some(file)) => {
            let shown = state.config_name().to_owned();
            let first = state.clone();
            let live = Live::new(state, reload, ConfigFiles::at(file), shown);
            let weak = Arc::downgrade(&live);
            let current: billing::Current =
                Arc::new(move || weak.upgrade().map(|live| live.state()));
            if let Some(usage) = first.usage() {
                usage.serve_from(Arc::clone(&current));
            }
            first.report_usage(current);
            Router::new().fallback_service(Switched(live))
        }
        _ => {
            let weak = Arc::downgrade(&state.0);
            let current: billing::Current = Arc::new(move || weak.upgrade().map(AppState));
            if let Some(usage) = state.usage() {
                usage.serve_from(Arc::clone(&current));
            }
            state.report_usage(current);
            routes(state)
        }
    }
}

/// The routes of `state`.
///
/// A request goes through, in order: the log lines of the request and its
/// attempts ([`log`](crate::log)), with the provider's own error text on
/// the attempt lines only while `log_provider_messages` is on,
/// the routing headers every answer carries ([`headers`](crate::headers)),
/// the gateway key check while authentication is on ([`auth`](crate::auth)),
/// the body limit, then its route. A body whose `Content-Length` is over
/// `max_request_bytes` is refused with 413 before it is read. The two `POST`
/// endpoints and a call to a provider's own API get their body read whole: one sent without a length is held to
/// the same limit as it arrives, and it must arrive within
/// `body_read_timeout_ms` (408 otherwise). No other request has its body
/// read into memory: a `GET` is answered without it, a path no route has
/// gets 404 and a method its route does not answer 405, both in the OpenAI
/// error shape, and what comes of the body is thrown away.
///
/// While authentication is off, every request but `/health` must name this
/// computer as its host and must not be a browser's request from another
/// site. A `GET` of a path outside `/v1` that the web page has, or that a
/// browser opens, is answered by the page ([`web`](crate::web)) and needs no
/// key. `GET /metrics` is there only while `[metrics]` is on, and has a check
/// of its own ([`metrics`](crate::metrics)).
///
/// The endpoints: `GET /health`, `POST /v1/audio/transcriptions`
/// ([`stt`](crate::stt)), `POST /v1/audio/speech` ([`tts`](crate::tts)),
/// `GET /v1/realtime` ([`realtime`](crate::realtime)), a provider's own API
/// under `/passthrough/` ([`pass_through`](crate::pass_through)),
/// `GET /v1/models` and `GET /v1/models/{model}`
/// ([`models`](crate::models)), and `GET /v1/audio/voices`
/// ([`voices`](crate::voices)).
pub(crate) fn routes(state: AppState) -> Router {
    let with_body = Router::new()
        .route(TRANSCRIPTIONS, post(transcriptions))
        .route(SPEECH, post(speech))
        .route(PASS_THROUGH, any(pass_through))
        .route_layer(DefaultBodyLimit::max(state.max_body()))
        .route_layer(middleware::from_fn_with_state(state.clone(), read_whole));
    let without_body = Router::new()
        .route(HEALTH, get(health))
        .route(MODELS, get(models::list))
        .route(ONE_MODEL, get(models::one))
        .route(VOICES, get(voices))
        .route(REALTIME, get(realtime))
        .route_layer(middleware::from_fn_with_state(state.clone(), set_aside));
    let mut router = with_body
        .merge(without_body)
        .merge(admin::router(&state))
        .fallback(fallback)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn_with_state(state.clone(), limit_length));
    if let Some(keys) = &state.0.keys {
        let door = auth::Door {
            keys: Arc::clone(keys),
            access: state.admin().map(|admin| admin.access_keys().clone()),
            drain_time: state.drain_time(),
        };
        router = router.layer(middleware::from_fn_with_state(door, require_key));
    } else {
        let gate = Gate {
            drain_time: state.drain_time(),
        };
        router = router.layer(middleware::from_fn_with_state(gate, same_machine));
    }
    if state.metrics().is_some() {
        // Outside the check of the gateway keys: who may read the metrics is a
        // question of its own.
        let own = get(metrics::endpoint::read)
            .fallback(method_not_allowed)
            .layer(middleware::from_fn_with_state(state.clone(), set_aside));
        router = router.route(METRICS, own);
    }
    router
        .layer(middleware::map_response(headers::always))
        .layer(middleware::from_fn_with_state(state.clone(), log_request))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

/// A request no route has: the web page's, or 404 in the OpenAI shape.
async fn fallback(State(state): State<AppState>, request: Request) -> Response {
    if web::is_page(&request) {
        web::answer(&request)
    } else {
        not_found(State(state), request).await
    }
}

async fn not_found(State(state): State<AppState>, request: Request) -> Response {
    let answer = ApiError::of(Code::NotFound).into_response();
    unread(answer, request.into_body(), state.drain_time())
}

async fn method_not_allowed(State(state): State<AppState>, request: Request) -> Response {
    let answer = ApiError::of(Code::MethodNotAllowed).into_response();
    unread(answer, request.into_body(), state.drain_time())
}
