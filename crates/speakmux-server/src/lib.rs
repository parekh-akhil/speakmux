//! The HTTP server of speakmux: an OpenAI-compatible gateway in front of the
//! routing engine.
//!
//! [`serve`] does everything `speakmux serve` does: it reads a
//! configuration, refuses to start on any problem, builds every provider,
//! binds its address, builds every chain, then serves until it is told to
//! stop. Its stages are public too, so a caller can see the bound address
//! or add to the application: [`check`] gives a [`Checked`] configuration,
//! which [`binds`](Checked::bind) the listener and builds the [`AppState`]
//! ([`Checked::ready`]); [`run`] serves an application on the listener.
//! [`prepare`] builds a state without a listener, and [`app`] is the
//! application of a state.
//!
//! The address is bound before anything is asked over the network, so that
//! a port in use is reported at once, and no connection is taken until
//! everything is built.
//!
//! # What the server answers
//!
//! - `GET /health` answers `{"status":"ok"}`, without a key, so that a
//!   process supervisor can check the server.
//! - `POST /v1/audio/transcriptions` transcribes a clip through a chain or
//!   a `provider/model`, as the OpenAI API does ([`stt`]), with headers
//!   that say how the request was routed ([`headers`]).
//! - `POST /v1/audio/speech` speaks text through a chain or a
//!   `provider/model`, as the OpenAI API does ([`tts`]), with the same
//!   headers.
//! - `GET /v1/realtime?intent=transcription` transcribes speech while it is
//!   spoken, over a WebSocket, as OpenAI's Realtime API does ([`realtime`]).
//! - `GET /v1/models` lists the chains and every `provider/model`, and
//!   `GET /v1/models/{model}` gives one of them ([`models`]).
//! - `GET /v1/audio/voices?model=` lists the voices of a text-to-speech
//!   model and the voice aliases a request to it may name ([`voices`]).
//! - `GET /metrics` gives numbers about the requests, for a monitoring tool,
//!   while `[metrics]` is on, to programs on this computer or to those with a
//!   key of its own ([`metrics`]).
//! - Every request but these two needs a gateway key while authentication is on
//!   ([`auth`]), except the web page: a `GET` outside `/v1` that the page has
//!   or that a browser opens ([`web`]). While authentication is off, a
//!   request must name this computer as its host and must not come from a
//!   page of another site (`host`).
//! - A body over `max_request_bytes`, a path no endpoint has and a method
//!   the endpoint of a path does not answer get error answers in the OpenAI
//!   shape ([`error`]). A 429 or 503 carries `Retry-After` when a target of
//!   its chain is cooling down for quota and the end of that cooldown is
//!   known.
//!
//! # Changing the configuration while serving
//!
//! A gateway started from a file with the admin API
//! ([`Checked::reloads_with`]) serves each request with its newest state:
//! the web page saves changes to the file and applies them, and reloads the
//! file after a hand edit, without a restart. A request in progress finishes
//! on the state it began with; a configuration with a problem is never
//! applied; the health of the targets that did not change carries over.
//!
//! One line is logged for each request and one for each of its attempts
//! through `tracing` ([`log`]); the binary chooses where they go.
//!
//! # Limits of a connection
//!
//! A request that is not valid HTTP gets a bare 400, and one whose headers
//! come to 64 KiB a bare 431, from the connection itself: such an answer has
//! no body and no routing header, and no line in the log.
//!
//! No client can hold a connection for ever: a connection whose request
//! headers have not all arrived within `header_read_timeout_ms` is closed
//! (a connection idle between two requests, or one that sends nothing, as
//! well), a request whose body has not all arrived within
//! `body_read_timeout_ms` gets 408 `request_timeout`, and a connection
//! whose client takes nothing of its answers for `write_timeout_ms` is
//! closed. At most
//! `max_connections` connections are served at once; a client that
//! connects while that many are open waits until one closes. Once told to stop,
//! the server takes no new connection and gives the requests in progress
//! `shutdown_grace_ms`; then it closes the connections left and [`run`]
//! returns.

pub mod access;
pub mod admin;
mod app;
pub mod auth;
pub mod billing;
mod body;
pub mod daily_bills;
mod ending;
pub mod error;
pub mod headers;
mod host;
mod inside;
mod listen;
mod live;
pub mod log;
pub mod metrics;
mod model;
pub mod models;
mod pass_through;
pub mod realtime;
mod routed;
mod start;
mod streamed;
mod streamed_text;
pub mod stt;
pub mod telemetry;
pub mod tts;
pub mod usage;
pub mod voices;
mod waiting;
pub mod web;
mod write_timeout;

use std::fmt;
use std::future::Future;
use std::io;

use speakmux_core::config::SecretSource;

pub use app::{AppState, HEALTH, app};
pub use inside::Inside;
pub use listen::run;
pub use live::ProviderHook;
pub use start::{Checked, check, prepare};

/// The text of a configuration file and the name it is shown by in
/// messages: the path as the user gave it.
#[derive(Debug, Clone, Copy)]
pub struct ConfigFile<'a> {
    /// The content of the file.
    pub text: &'a str,
    /// The name of the file in messages, such as `config.toml`.
    pub name: &'a str,
}

/// Why the server did not start, or stopped with an error.
#[derive(Debug)]
pub enum ServeError {
    /// The configuration cannot be served. Each problem is one line, as
    /// `check-config` prints it: `file:line:column: message`, or
    /// `file: message` when its place in the file is not known; those come
    /// first. No line holds the value of a secret.
    Refused {
        /// The problems, one line each.
        problems: Vec<String>,
    },
    /// The address of `listen` could not be bound.
    Bind {
        /// The name of the configuration file in messages.
        file: String,
        /// The address as the configuration writes it.
        listen: String,
        /// What the operating system said.
        source: io::Error,
    },
}

/// What the message of [`ServeError::Bind`] adds when the address is in use.
const ADDRESS_IN_USE: &str =
    "; another program may use the address: stop it, or change `listen` in `[server]`";

impl fmt::Display for ServeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { problems } => f.write_str(&problems.join("\n")),
            Self::Bind {
                file,
                listen,
                source,
            } => {
                write!(
                    f,
                    "{file}: the server could not listen on `{listen}`: {source}"
                )?;
                if source.kind() == io::ErrorKind::AddrInUse {
                    f.write_str(ADDRESS_IN_USE)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ServeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Refused { .. } => None,
            Self::Bind { source, .. } => Some(source),
        }
    }
}

/// Starts the server of `file`, with the secrets of `env`, and serves until
/// `shutdown` completes: [`check`], then [`serve_checked`].
///
/// # Errors
///
/// Returns [`ServeError::Refused`] with every problem when the
/// configuration cannot be served (see [`check`] and [`Checked::ready`]),
/// and [`ServeError::Bind`] when the address of `listen` cannot be bound.
pub async fn serve(
    file: ConfigFile<'_>,
    env: &dyn SecretSource,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    serve_checked(check(file, env)?, shutdown).await
}

/// Serves a checked configuration until `shutdown` completes: its address
/// is bound ([`Checked::bind`]), then its state is made ready
/// ([`Checked::ready`]), then [`run`] serves [`app`] of it.
///
/// Nothing is served before every chain is built: a client that connects
/// sooner waits. When `shutdown` completes no new connection is taken, and
/// the requests in progress get `shutdown_grace_ms` to finish before this
/// returns.
///
/// # Errors
///
/// Returns [`ServeError::Bind`] when the address of `listen` cannot be
/// bound, before anything is asked over the network, and
/// [`ServeError::Refused`] when a chain cannot be built.
pub async fn serve_checked(
    checked: Checked,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    let listener = checked.bind().await?;
    let state = checked.ready().await?;
    run(listener, app(state.clone()), state.server(), shutdown).await;
    if let Some((metrics, _)) = state.metrics() {
        metrics.send_last().await;
    }
    Ok(())
}
