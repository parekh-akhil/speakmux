//! The listener's loop: one task per connection, at most `max_connections`
//! at once, each served by hyper over HTTP/1.1 with a time limit on its
//! request headers and on writes that make no progress, and a shutdown that
//! waits for the requests in progress no longer than `shutdown_grace_ms`.
//!
//! A connection that becomes a WebSocket leaves this loop: it is no longer
//! one of `max_connections`, and its session runs in a task of its own. Each
//! request carries a [`Lifetime`], by which such a session hears of the
//! shutdown and the shutdown waits for it.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::ConnectInfo;
use hyper::Request;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use speakmux_core::config::ServerConfig;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;
use tower::ServiceExt;

use crate::write_timeout::WriteTimeout;

/// How long the loop waits before it accepts again after an error that is
/// not about one connection, such as too many open files.
const AFTER_ACCEPT_ERROR: Duration = Duration::from_secs(1);

/// The most bytes the request line and the headers of a request may have,
/// 64 KiB: a client that sends more without ending them gets a bare 431 and
/// its connection is closed. They are held in memory before a key is
/// checked, so this bounds what a client without one can fill. Without it
/// the limit is hyper's read buffer, about 400 KiB for each connection. A
/// request with a long token, a few KiB, is far below it.
///
/// It is a limit on the headers and not on the read buffer
/// (`max_buf_size`), because bodies are read through that buffer too: one of
/// 64 KiB made uploads about three times slower.
const MAX_HEADER_BYTES: usize = 64 * 1024;

/// How long a stopped server waits for the sessions it has cut off to say
/// that they are over.
const CUT_OFF: Duration = Duration::from_secs(1);

/// What the server is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    Serving,
    /// It was told to stop, and what is in progress may finish.
    Finishing,
    /// The time for that is over.
    Over,
}

/// How a session that outlives its request hears that the server stops. The
/// server waits for it while it is held.
#[derive(Debug, Clone)]
pub(crate) struct Lifetime {
    phase: watch::Receiver<Phase>,
    _held: mpsc::Sender<()>,
}

impl Lifetime {
    /// Waits until the server was told to stop.
    pub(crate) async fn finishing(&mut self) {
        // An error means the loop is gone, which is a stop too.
        let _ = self
            .phase
            .wait_for(|phase| *phase >= Phase::Finishing)
            .await;
    }

    /// Waits until the time to finish is over.
    pub(crate) async fn over(&mut self) {
        let _ = self.phase.wait_for(|phase| *phase == Phase::Over).await;
    }
}

/// Serves `router` on `listener`, with the time limits of `server`, until
/// `shutdown` completes.
///
/// Each connection is served over HTTP/1.1; one whose request headers have
/// not all arrived within `header_read_timeout_ms` is closed, and so is one
/// that sends nothing for that long, before its first request or between
/// two (the idle time of keep-alive). One that sends 64 KiB without ending
/// its request headers gets a bare 431 and is closed. One whose client does not read its
/// answers is closed once a write has made no progress for
/// `write_timeout_ms`.
///
/// When `shutdown` completes the listener is closed, so no new connection is
/// taken, and every connection is told to close once its request in
/// progress is answered. Requests in progress and live transcriptions get
/// `shutdown_grace_ms` to finish; the connections still open then are closed,
/// dropping whatever they were doing, and this returns.
///
/// At most `max_connections` connections are served at once. While that
/// many are open no other is accepted: a client that connects waits in the
/// operating system's listen backlog until one closes.
///
/// An error of the listener does not stop the server: an error about one
/// connection is skipped, and after any other (too many open files, for
/// example) the loop waits a second before it accepts again; a shutdown
/// during that second is seen at once. Both are logged.
pub async fn run(
    listener: TcpListener,
    router: Router,
    server: &ServerConfig,
    shutdown: impl Future<Output = ()> + Send + 'static,
) {
    if let Ok(address) = listener.local_addr() {
        tracing::info!(%address, "speakmux is listening");
    }
    let limits = Limits {
        header_read: server.header_read_timeout(),
        write: server.write_timeout(),
    };
    let slots = Arc::new(Semaphore::new(slot_count(server)));
    let (stop, phase) = watch::channel(Phase::Serving);
    let (held, sessions) = mpsc::channel(1);
    let lifetime = Lifetime { phase, _held: held };
    let mut connections = JoinSet::new();
    let mut shutdown = std::pin::pin!(shutdown);
    let mut pause = std::pin::pin!(tokio::time::sleep(Duration::ZERO));
    let mut paused = false;
    let mut slot: Option<OwnedSemaphorePermit> = None;
    loop {
        tokio::select! {
            () = &mut shutdown => break,
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
            () = &mut pause, if paused => paused = false,
            acquired = Arc::clone(&slots).acquire_owned(), if slot.is_none() && !paused => {
                // The semaphore is never closed, so this always holds a slot.
                let Ok(acquired) = acquired else { break };
                slot = Some(acquired);
            }
            accepted = listener.accept(), if slot.is_some() && !paused => match accepted {
                Ok((stream, peer)) => {
                    let router = router.clone();
                    let served = connection(stream, peer, router, limits, lifetime.clone());
                    let held = slot.take();
                    connections.spawn(async move {
                        served.await;
                        drop(held);
                    });
                }
                Err(error) => {
                    if let Some(wait) = after_accept_error(&error) {
                        pause.as_mut().reset(Instant::now() + wait);
                        paused = true;
                    }
                }
            },
        }
    }
    drop((listener, lifetime));
    close(connections, sessions, &stop, server.shutdown_grace()).await;
    tracing::info!("speakmux has stopped");
}

/// `max_connections` of `server` as a count of semaphore permits.
fn slot_count(server: &ServerConfig) -> usize {
    // At most 65535, which fits the `usize` of every platform.
    usize::try_from(server.max_connections).unwrap_or(usize::MAX)
}

/// Tells every connection to close once its request in progress is
/// answered, and every session to finish, and waits for them no longer than
/// `grace`; then closes those left. `sessions` ends once nothing holds a
/// [`Lifetime`].
async fn close(
    mut connections: JoinSet<()>,
    mut sessions: mpsc::Receiver<()>,
    stop: &watch::Sender<Phase>,
    grace: Duration,
) {
    // The receivers live in the connections and the sessions, so sending
    // only fails when none is left, which needs no telling.
    let _ = stop.send(Phase::Finishing);
    let drained = async {
        while connections.join_next().await.is_some() {}
        sessions.recv().await;
    };
    if tokio::time::timeout(grace, drained).await.is_err() {
        tracing::warn!(
            left = connections.len(),
            "the shutdown grace is over: the connections left are closed"
        );
        connections.shutdown().await;
        let _ = stop.send(Phase::Over);
        let _ = tokio::time::timeout(CUT_OFF, sessions.recv()).await;
    }
}

/// The time limits of one connection.
#[derive(Clone, Copy)]
struct Limits {
    /// `header_read_timeout_ms`.
    header_read: Duration,
    /// `write_timeout_ms`.
    write: Duration,
}

/// Serves the connection `stream` from `peer` until it closes or becomes a
/// WebSocket, or until the server stops: then the request in progress is
/// answered and the connection closed. Each request carries the peer's
/// address as a [`ConnectInfo`], for the checks that depend on where a
/// request comes from, and `lifetime`.
async fn connection(
    stream: TcpStream,
    peer: SocketAddr,
    router: Router,
    limits: Limits,
    mut lifetime: Lifetime,
) {
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .max_header_size(MAX_HEADER_BYTES)
        .header_read_timeout(limits.header_read);
    let given = lifetime.clone();
    let router = router.map_request(move |mut request: Request<Incoming>| {
        request.extensions_mut().insert(ConnectInfo(peer));
        request.extensions_mut().insert(given.clone());
        request
    });
    let service = TowerToHyperService::new(router);
    let stream = TokioIo::new(WriteTimeout::new(stream, limits.write));
    let served = builder.serve_connection(stream, service).with_upgrades();
    let mut served = std::pin::pin!(served);
    tokio::select! {
        result = served.as_mut() => {
            log_connection_end(result);
            return;
        }
        () = lifetime.finishing() => {}
    }
    served.as_mut().graceful_shutdown();
    log_connection_end(served.await);
}

/// Logs a connection that ended with an error, such as headers that took
/// too long or a client that did not read, at the level of a detail.
fn log_connection_end(result: Result<(), hyper::Error>) {
    if let Err(error) = result {
        tracing::debug!(%error, "a connection ended with an error");
    }
}

/// Logs an error of the listener, and says how long to wait before the
/// next accept: not at all after an error about one connection, and
/// [`AFTER_ACCEPT_ERROR`] after any other.
fn after_accept_error(error: &io::Error) -> Option<Duration> {
    let one_connection = matches!(
        error.kind(),
        io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
    );
    tracing::warn!(%error, "a connection could not be accepted");
    (!one_connection).then_some(AFTER_ACCEPT_ERROR)
}
