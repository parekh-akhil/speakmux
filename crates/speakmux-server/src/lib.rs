//! The HTTP server of speakmux: an OpenAI-compatible gateway in front of the
//! routing engine.
//!
//! [`serve`] does everything `speakmux serve` does: it reads a
//! configuration, refuses to start on any problem, builds every provider,
//! chain and direct chain, then listens until it is told to stop. Its three
//! stages are public too, so a caller can see the bound address or add to
//! the application: [`prepare`] builds the [`AppState`], [`bind`] opens the
//! listener and [`run`] serves an application on it. [`app`] is the
//! application of a state.
//!
//! # What the server answers
//!
//! - `GET /health` answers `{"status":"ok"}`, without a key, so that a
//!   process supervisor can check the server.
//! - `POST /v1/audio/transcriptions` transcribes a clip through a chain or
//!   a `provider/model`, as the OpenAI API does ([`stt`]), with headers
//!   that say how the request was routed ([`headers`]).
//! - Every other request needs a gateway key while authentication is on
//!   ([`auth`]).
//! - A body over `max_request_bytes`, a path no endpoint has and a method
//!   the endpoint of a path does not answer get error answers in the OpenAI
//!   shape ([`error`]).
//!
//! One line is logged for each request through `tracing` ([`log`]); the
//! binary chooses where it goes.

mod app;
pub mod auth;
pub mod error;
pub mod headers;
pub mod log;
mod model;
mod start;
pub mod stt;

use std::fmt;
use std::future::Future;
use std::io;

use axum::Router;
use speakmux_core::config::SecretSource;
use tokio::net::TcpListener;

pub use app::{AppState, HEALTH, app};
pub use start::prepare;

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
        /// The address as the configuration writes it.
        listen: String,
        /// What the operating system said.
        source: io::Error,
    },
    /// The server stopped with an error of its listener.
    Serve(io::Error),
}

impl fmt::Display for ServeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { problems } => f.write_str(&problems.join("\n")),
            Self::Bind { listen, source } => {
                write!(f, "the server could not listen on {listen}: {source}")
            }
            Self::Serve(source) => write!(f, "the server stopped with an error: {source}"),
        }
    }
}

impl std::error::Error for ServeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Refused { .. } => None,
            Self::Bind { source, .. } | Self::Serve(source) => Some(source),
        }
    }
}

/// Starts the server of `file`, with the secrets of `env`, and serves until
/// `shutdown` completes: [`prepare`], [`bind`], then [`run`] of [`app`].
///
/// Nothing is served before every check has passed and every chain is
/// built. When `shutdown` completes no new connection is taken, and the
/// requests in progress are answered before this returns.
///
/// # Errors
///
/// Returns [`ServeError::Refused`] with every problem when the
/// configuration cannot be served (see [`prepare`]), [`ServeError::Bind`]
/// when the address of `listen` cannot be bound, and [`ServeError::Serve`]
/// when the listener fails.
pub async fn serve(
    file: ConfigFile<'_>,
    env: &dyn SecretSource,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    let state = prepare(file, env).await?;
    let listener = bind(&state).await?;
    run(listener, app(state), shutdown).await
}

/// Opens the listener on the address of `listen` in the configuration of
/// `state`. A port of 0 lets the system choose one; the listener's
/// `local_addr` says which.
///
/// # Errors
///
/// Returns [`ServeError::Bind`] when the address cannot be bound, for
/// example because another program holds the port.
pub async fn bind(state: &AppState) -> Result<TcpListener, ServeError> {
    let listen = &state.server().listen;
    TcpListener::bind(listen.addr())
        .await
        .map_err(|source| ServeError::Bind {
            listen: listen.to_string(),
            source,
        })
}

/// Serves `router` on `listener` until `shutdown` completes. Then no new
/// connection is taken: the listener is closed, and the requests in
/// progress are answered, each within the deadline of its chain, before
/// this returns.
///
/// # Errors
///
/// Returns [`ServeError::Serve`] when the listener fails.
pub async fn run(
    listener: TcpListener,
    router: Router,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    if let Ok(address) = listener.local_addr() {
        tracing::info!(%address, "speakmux is listening");
    }
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown)
        .await
        .map_err(ServeError::Serve)?;
    tracing::info!("speakmux has stopped");
    Ok(())
}
