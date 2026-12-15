//! The listener's loop: one task per connection, each served by hyper over
//! HTTP/1.1 with a time limit on its request headers, and a shutdown that
//! waits for the requests in progress no longer than `shutdown_grace_ms`.

use std::future::Future;
use std::io;
use std::time::Duration;

use axum::Router;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use speakmux_core::config::ServerConfig;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinSet;

/// How long the loop waits before it accepts again after an error that is
/// not about one connection, such as too many open files.
const AFTER_ACCEPT_ERROR: Duration = Duration::from_secs(1);

/// Serves `router` on `listener`, with the time limits of `server`, until
/// `shutdown` completes.
///
/// Each connection is served over HTTP/1.1; one whose request headers have
/// not all arrived within `header_read_timeout_ms` is closed. When
/// `shutdown` completes the listener is closed, so no new connection is
/// taken, and every connection is told to close once its request in
/// progress is answered. Requests in progress get `shutdown_grace_ms` to
/// finish; the connections still open then are closed, dropping whatever
/// they were doing, and this returns.
///
/// An error of the listener does not stop the server: an error about one
/// connection is skipped, and after any other (too many open files, for
/// example) the loop waits a second before it accepts again. Both are
/// logged.
pub async fn run(
    listener: TcpListener,
    router: Router,
    server: &ServerConfig,
    shutdown: impl Future<Output = ()> + Send + 'static,
) {
    if let Ok(address) = listener.local_addr() {
        tracing::info!(%address, "speakmux is listening");
    }
    let header_timeout = server.header_read_timeout();
    let (stop, stopping) = watch::channel(false);
    let mut connections = JoinSet::new();
    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        tokio::select! {
            () = &mut shutdown => break,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    let served = connection(stream, router.clone(), header_timeout, stopping.clone());
                    connections.spawn(served);
                }
                Err(error) => after_accept_error(&error).await,
            },
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    }
    drop(listener);
    // The receivers live in the connections, so sending only fails when no
    // connection is left, which needs no telling.
    let _ = stop.send(true);
    let drained = async { while connections.join_next().await.is_some() {} };
    if tokio::time::timeout(server.shutdown_grace(), drained)
        .await
        .is_err()
    {
        tracing::warn!(
            left = connections.len(),
            "the shutdown grace is over: the connections left are closed"
        );
        connections.shutdown().await;
    }
    tracing::info!("speakmux has stopped");
}

/// Serves the connection `stream` until it closes, or until `stopping`
/// turns true: then the request in progress is answered and the connection
/// closed.
async fn connection(
    stream: TcpStream,
    router: Router,
    header_timeout: Duration,
    mut stopping: watch::Receiver<bool>,
) {
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(header_timeout);
    let service = TowerToHyperService::new(router);
    let served = builder.serve_connection(TokioIo::new(stream), service);
    let mut served = std::pin::pin!(served);
    tokio::select! {
        result = served.as_mut() => {
            log_connection_end(result);
            return;
        }
        // An error means the loop is gone, which is a stop too.
        _ = stopping.wait_for(|stop| *stop) => {}
    }
    served.as_mut().graceful_shutdown();
    log_connection_end(served.await);
}

/// Logs a connection that ended with an error, such as headers that took
/// too long, at the level of a detail.
fn log_connection_end(result: Result<(), hyper::Error>) {
    if let Err(error) = result {
        tracing::debug!(%error, "a connection ended with an error");
    }
}

/// Logs an error of the listener and, unless it is about one connection
/// only, waits before the next accept.
async fn after_accept_error(error: &io::Error) {
    let one_connection = matches!(
        error.kind(),
        io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
    );
    tracing::warn!(%error, "a connection could not be accepted");
    if !one_connection {
        tokio::time::sleep(AFTER_ACCEPT_ERROR).await;
    }
}
