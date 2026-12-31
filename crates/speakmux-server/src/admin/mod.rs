//! The admin API of the web page, under `/admin/api/`: setup, sign-in and
//! sign-out (module `auth`), what the page shows of the running gateway
//! (module `read`), the requests of the usage log and their sums (module
//! `usage`), changes to the configuration, saved to the file and applied
//! without a restart (module `config`), the access keys of apps (module
//! `access_keys`), voices made from a recording (module `cloned_voices`), the speech models of this computer (module
//! `local_models`), and the playground, which runs Speak and Listen for a
//! signed-in admin: the same handlers as `/v1/audio/speech`,
//! `/v1/audio/transcriptions`, `/v1/models` and `/v1/audio/voices`, under
//! `/admin/api/playground/`. A playground answer with a known price
//! carries its estimated cost ([`crate::usage::COST_HEADER`]).
//!
//! # Who may call it
//!
//! Every request passes the guard (module `guard`) first. Without
//! `allow_remote` in `[admin]`, a request gets 403 `admin_not_local`,
//! whatever `listen` is, when its peer is not a loopback address, when it
//! carries a header that a proxy adds, or when its `Host` or its `Origin`
//! does not name this computer. A request that changes something (any method
//! but `GET` and `HEAD`) must carry `X-Speakmux-Request: 1` and come from the
//! gateway's own page (`Sec-Fetch-Site: same-origin`, or an `Origin` that
//! names the host it was sent to); otherwise 403 `forbidden_origin`, and
//! nothing changes.
//! Every endpoint but the session's state, setup and sign-in needs a
//! running session: 401 `not_signed_in` otherwise. The gateway keys of
//! `[server.auth]` play no part: the admin signs in with the admin
//! password, and the browser never holds a gateway key.
//!
//! The `speakmux` commands call the same API with a key of their own (module
//! `command`), and two endpoints are for them only.
//!
//! The answers are JSON; an error is in the OpenAI shape with a code of
//! the admin API ([`AdminError`]). [`openapi`] describes every JSON
//! endpoint.

mod access_keys;
mod auth;
mod cloned_voices;
mod command;
mod config;
mod error;
mod guard;
mod hashing;
mod local_models;
mod metrics_settings;
pub mod password;
mod proxy_settings;
mod read;
mod secret;
mod session;
mod slow;
mod state;
mod telemetry_settings;
mod usage;
mod voice_settings;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};
use utoipa::OpenApi;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt as _};
use utoipa_axum::routes;

pub(crate) use cloned_voices::run as run_cloned_voices;
pub use command::{COMMAND_KEY_PREFIX, SETUP_LINK, STOP};
pub use error::AdminError;
pub use guard::REQUEST_HEADER;
pub(crate) use guard::from_this_computer;
pub use local_models::LocalModels;
pub(crate) use local_models::run as run_local_models;
pub use password::{MAX_PASSWORD_CHARS, MIN_PASSWORD_CHARS};
pub use session::COOKIE;
pub use state::{Admin, Opened, SESSION_LIMITS, SETUP_CODE_LIFETIME, setup_link};

use crate::app::AppState;
use crate::body::{read_whole, set_aside};
use crate::models;
use crate::realtime;
use crate::stt::transcriptions;
use crate::tts::speech;
use crate::voices::voices;

/// Where the admin API is.
pub const ADMIN_API: &str = "/admin/api";

/// The start of every path of the playground.
pub const PLAYGROUND: &str = "/admin/api/playground/";

/// The playground's text-to-speech endpoint, under [`ADMIN_API`].
pub const PLAYGROUND_SPEECH: &str = "/playground/speech";

/// The playground's speech-to-text endpoint, under [`ADMIN_API`].
pub const PLAYGROUND_TRANSCRIPTIONS: &str = "/playground/transcriptions";

/// The playground's list of models, under [`ADMIN_API`]: `GET /v1/models`.
pub const PLAYGROUND_MODELS: &str = "/playground/models";

/// The playground's list of voices, under [`ADMIN_API`]: `GET
/// /v1/audio/voices`.
pub const PLAYGROUND_VOICES: &str = "/playground/voices";

/// The playground's live transcription, under [`ADMIN_API`]: `GET
/// /v1/realtime`.
pub const PLAYGROUND_REALTIME: &str = "/playground/realtime";

/// The description of the admin API as a whole.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "speakmux admin API",
        description = "The API of the web page of a speakmux gateway. Every request must come \
                       from the gateway's own page; every change carries `X-Speakmux-Request: 1`. \
                       Errors are in the OpenAI shape, `{\"error\": {\"message\", \"type\", \
                       \"param\", \"code\"}}`.",
        license(name = "Apache-2.0")
    ),
    tags(
        (name = "session", description = "Setup, sign-in and sign-out"),
        (name = "gateway", description = "What the page shows of the running gateway"),
        (name = "usage", description = "The speech requests the usage log keeps, and their sums"),
        (name = "settings", description = "Changing the configuration: services, keys, routes, voices and languages, saved to the file and applied without a restart"),
        (name = "access", description = "Access keys for apps: made, renamed, turned off and on, and deleted"),
        (name = "voices", description = "Voices made from a recording of someone who agreed: made, listed and deleted"),
        (name = "local", description = "The speech models on this computer: downloaded and removed"),
    )
)]
struct AdminApi;

/// The routes of the admin API and its description, before the state is
/// given. The route that takes a recording gets the limits of `state` for a
/// body; there is none for the description alone.
fn parts(
    state: Option<&AppState>,
) -> (Router<AppState>, utoipa::openapi::OpenApi, Router<AppState>) {
    let open: OpenApiRouter<AppState> = OpenApiRouter::new()
        .routes(routes!(auth::session_state))
        .routes(routes!(auth::set_up))
        .routes(routes!(auth::sign_in))
        .routes(routes!(auth::sign_out));
    let mut recordings = routes!(cloned_voices::cloned_voices, cloned_voices::clone_voice);
    if let Some(state) = state {
        recordings = recordings
            .layer(DefaultBodyLimit::max(state.max_body()))
            .layer(middleware::from_fn_with_state(state.clone(), read_whole));
    }
    let signed_in: OpenApiRouter<AppState> = OpenApiRouter::new()
        .routes(recordings)
        .routes(routes!(cloned_voices::delete_cloned_voice))
        .routes(routes!(read::status))
        .routes(routes!(read::services))
        .routes(routes!(read::routes))
        .routes(routes!(voice_settings::voice_settings))
        .routes(routes!(proxy_settings::proxy_settings))
        .routes(routes!(metrics_settings::metrics_settings))
        .routes(routes!(telemetry_settings::telemetry_settings))
        .routes(routes!(read::health))
        .routes(routes!(read::problems))
        .routes(routes!(usage::activity))
        .routes(routes!(usage::activity_detail))
        .routes(routes!(usage::usage))
        .routes(routes!(usage::usage_csv))
        .routes(routes!(config::config_state))
        .routes(routes!(config::save))
        .routes(routes!(config::reload))
        .routes(routes!(config::undo))
        .routes(routes!(config::test_key))
        .routes(routes!(config::kinds))
        .routes(routes!(access_keys::list, access_keys::make))
        .routes(routes!(access_keys::edit, access_keys::delete))
        .routes(routes!(local_models::list_models))
        .routes(routes!(local_models::download_model))
        .routes(routes!(local_models::remove_model));
    let (open, mut api) = OpenApiRouter::with_openapi(AdminApi::openapi())
        .nest(ADMIN_API, open)
        .split_for_parts();
    let (signed_in, more) = OpenApiRouter::new()
        .nest(ADMIN_API, signed_in)
        .split_for_parts();
    api.merge(more);
    (open, api, signed_in)
}

/// The description of the admin API, as OpenAPI 3.1. `cargo xtask gen-api`
/// writes it to `web/src/api/openapi.json`, from which the page's types
/// are generated.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    parts(None).1
}

/// The routes of the admin API for `state`, with their checks. Empty when
/// `state` has no admin API.
pub(crate) fn router(state: &AppState) -> Router<AppState> {
    if state.admin().is_none() {
        return Router::new();
    }
    let (open, _, signed_in) = parts(Some(state));
    let playground = Router::new()
        .route(
            &format!("{ADMIN_API}{PLAYGROUND_TRANSCRIPTIONS}"),
            post(transcriptions),
        )
        .route(&format!("{ADMIN_API}{PLAYGROUND_SPEECH}"), post(speech))
        .route_layer(DefaultBodyLimit::max(state.max_body()))
        .route_layer(middleware::from_fn_with_state(state.clone(), read_whole));
    let lists = Router::new()
        .route(
            &format!("{ADMIN_API}{PLAYGROUND_MODELS}"),
            get(models::list),
        )
        .route(&format!("{ADMIN_API}{PLAYGROUND_VOICES}"), get(voices))
        .route(
            &format!("{ADMIN_API}{PLAYGROUND_REALTIME}"),
            get(realtime::playground),
        )
        .route_layer(middleware::from_fn_with_state(state.clone(), set_aside));
    let signed_in =
        signed_in
            .merge(playground)
            .merge(lists)
            .route_layer(middleware::from_fn_with_state(
                state.clone(),
                guard::signed_in,
            ));
    let commands = Router::new()
        .route(&format!("{ADMIN_API}{STOP}"), post(command::stop))
        .route(
            &format!("{ADMIN_API}{SETUP_LINK}"),
            post(command::new_setup_link),
        )
        .route_layer(middleware::from_fn(command::commands_only));
    open.merge(signed_in)
        .merge(commands)
        .route_layer(middleware::from_fn_with_state(state.clone(), guard::guard))
}

/// Whether `path` is a path of the admin API.
#[must_use]
pub fn is_admin_path(path: &str) -> bool {
    path.strip_prefix(ADMIN_API)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}
