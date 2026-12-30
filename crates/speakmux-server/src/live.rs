//! Changing the configuration of a running gateway without a restart.
//!
//! [`app`](crate::app) of a state that may reload serves every request with
//! the router of the newest state ([`Live`]): a request takes the state of
//! the moment it arrives and finishes on it, whatever comes after. A new
//! state is built from a text and the secrets file with the same checks and
//! the same build as `serve` ([`Live::build`]); only a state that was built
//! whole is switched to ([`Live::switch`]). The health of the targets that
//! did not change and the usage log carry over.

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use arc_swap::ArcSwap;
use axum::Router;
use axum::extract::Request;
use axum::response::Response;
use speakmux_core::config::{Config, ConfigFiles, SecretSource, SecretsFile, WithSecrets};
use speakmux_core::routing::chain::Providers;
use tower::{Service, ServiceExt as _};

use crate::app::{AppState, routes};
use crate::start::check;
use crate::{ConfigFile, ServeError};

/// What changes the providers of a configuration before its chains are
/// built, for a program that serves providers of its own: applied at start
/// and again at each reload.
pub type ProviderHook = Arc<dyn Fn(Providers) -> Providers + Send + Sync>;

/// What a reload needs besides the files: the environment that `env:NAME`
/// is read from, the hook of the providers, and whether it is for a command.
#[derive(Clone)]
pub(crate) struct Reload {
    pub env: Arc<dyn SecretSource + Send + Sync>,
    pub hook: Option<ProviderHook>,
    /// What a command that answers itself leaves out.
    pub left_out: LeftOut,
}

/// What a state does without, for a command that answers itself
/// ([`Inside`](crate::Inside)). A gateway leaves nothing out.
#[derive(Clone, Copy, Default)]
pub(crate) struct LeftOut {
    /// No usage is logged, and no bill is read.
    pub usage: bool,
    /// No provider is asked for its voices.
    pub voices: bool,
}

/// The state that serves the requests, and how to build the next one.
pub(crate) struct Live {
    current: ArcSwap<Current>,
    reload: Reload,
    files: ConfigFiles,
    /// The name of the configuration file in messages.
    shown: String,
    /// One change at a time.
    turn: tokio::sync::Mutex<()>,
}

/// A state and its router.
struct Current {
    state: AppState,
    router: Router,
}

impl Live {
    /// Serves `state` until the next switch. `files` are the configuration
    /// file it came from, shown in messages as `shown`.
    pub fn new(state: AppState, reload: Reload, files: ConfigFiles, shown: String) -> Arc<Self> {
        let router = routes(state.clone());
        Arc::new(Self {
            current: ArcSwap::from_pointee(Current { state, router }),
            reload,
            files,
            shown,
            turn: tokio::sync::Mutex::new(()),
        })
    }

    /// The state that serves requests now.
    pub fn state(&self) -> AppState {
        self.current.load().state.clone()
    }

    /// The configuration file, its secrets file and its backups.
    pub fn files(&self) -> &ConfigFiles {
        &self.files
    }

    /// The environment `env:NAME` is read from.
    pub fn env(&self) -> &(dyn SecretSource + Send + Sync) {
        self.reload.env.as_ref()
    }

    /// Waits for the turn to change the configuration: one change, reload or
    /// undo at a time.
    pub async fn turn(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.turn.lock().await
    }

    /// Builds the state of `text` with `secrets`, as `serve` does, after
    /// the state that serves now: the same admin API and usage log, and the
    /// health of every target that did not change. Nothing is switched.
    ///
    /// # Errors
    ///
    /// The problems, one line each, as `check-config` prints them, when the
    /// configuration cannot be served.
    pub async fn build(&self, text: &str, secrets: &SecretsFile) -> Result<AppState, Vec<String>> {
        let now = self.state();
        let checked = {
            let env = WithSecrets {
                env: self.reload.env.as_ref(),
                secrets,
            };
            let file = ConfigFile {
                text,
                name: &self.shown,
            };
            check(file, &env).map_err(lines)?
        };
        let mut checked = checked.after(&now, self.reload.clone());
        if let Some(admin) = now.admin() {
            checked = checked.with_admin(admin.clone());
        }
        let state = checked.ready().await.map_err(lines)?;
        carry_health(&now, &state);
        Ok(state)
    }

    /// Serves `state` from the next request on, and gives the settings that
    /// changed but take effect only at a restart.
    pub fn switch(&self, state: AppState) -> Vec<&'static str> {
        let before = self.state();
        let waiting = restart_needed(before.config(), state.config());
        if let Some((numbers, _)) = before.metrics()
            && state.metrics().is_none()
        {
            numbers.send_to(None);
        }
        state.send_metrics();
        let router = routes(state.clone());
        self.current.store(Arc::new(Current {
            state: state.clone(),
            router,
        }));
        if !state.telemetry().sends(state.config()) {
            state.telemetry().stopped();
        }
        waiting
    }
}

/// The lines of an error that refused a configuration.
fn lines(error: ServeError) -> Vec<String> {
    error.to_string().lines().map(str::to_owned).collect()
}

/// Carries the health of each chain of `before` to the chain of the same
/// name in `after`, for the keys that stayed.
fn carry_health(before: &AppState, after: &AppState) {
    let (old, new) = (before.config(), after.config());
    let key = |entry: &str, place: usize| new.key_place(old, entry, place);
    for (name, chain) in after.chains() {
        if let Some(earlier) = before.chain(name) {
            chain.carry_health_from(earlier, &key);
        }
    }
    for (name, direct) in after.directs() {
        let Some(earlier) = before.direct(name) else {
            continue;
        };
        for (chain, old_chain) in [(&direct.stt, &earlier.stt), (&direct.tts, &earlier.tts)] {
            if let (Some(chain), Some(old_chain)) = (chain, old_chain) {
                chain.carry_health_from(old_chain, &key);
            }
        }
    }
}

/// The settings that differ between `before` and `after` and take effect
/// only when the gateway starts.
pub(crate) fn restart_needed(before: &Config, after: &Config) -> Vec<&'static str> {
    let (old, new) = (&before.server, &after.server);
    [
        (old.listen != new.listen, "listen"),
        (
            old.max_connections != new.max_connections,
            "max_connections",
        ),
        (
            old.header_read_timeout_ms != new.header_read_timeout_ms,
            "header_read_timeout_ms",
        ),
        (
            old.write_timeout_ms != new.write_timeout_ms,
            "write_timeout_ms",
        ),
        (
            old.shutdown_grace_ms != new.shutdown_grace_ms,
            "shutdown_grace_ms",
        ),
        (before.admin != after.admin, "[admin]"),
        (before.store != after.store, "[store]"),
        (
            before.usage.retention_days != after.usage.retention_days,
            "retention_days",
        ),
    ]
    .into_iter()
    .filter_map(|(changed, name)| changed.then_some(name))
    .collect()
}

/// The service that hands each request to the router of the newest state,
/// with the [`Live`] it came from for the endpoints that change it.
#[derive(Clone)]
pub(crate) struct Switched(pub Arc<Live>);

impl Service<Request> for Switched {
    type Response = Response;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, _context: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, mut request: Request) -> Self::Future {
        let router = self.0.current.load().router.clone();
        request.extensions_mut().insert(Arc::clone(&self.0));
        Box::pin(router.oneshot(request))
    }
}
