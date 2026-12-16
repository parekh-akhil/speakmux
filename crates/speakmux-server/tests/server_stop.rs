//! The server never waits on a client for ever: headers and bodies that do
//! not arrive in time end their connection or request, and a server told to
//! stop stops within `shutdown_grace_ms`, whatever is still in progress.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::routing::get;
use server_common::{KEY, Running, client, env, server_config, state};
use speakmux_server::app;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;

/// The longest any of these tests waits for something that should happen
/// much sooner.
const BOUND: Duration = Duration::from_secs(5);

/// Reads until the server closes the connection, and returns what it sent.
async fn until_closed(stream: &mut TcpStream) -> String {
    let mut answer = Vec::new();
    let read = tokio::time::timeout(BOUND, stream.read_to_end(&mut answer)).await;
    assert!(read.is_ok(), "the server kept the connection open");
    String::from_utf8_lossy(&answer).into_owned()
}

/// A connection that has sent part of its headers.
async fn stalled_headers(server: &Running) -> TcpStream {
    let mut stream = TcpStream::connect(server.addr).await.unwrap();
    stream
        .write_all(b"GET /health HTTP/1.1\r\nhost: zq\r\n")
        .await
        .unwrap();
    stream
}

#[tokio::test]
async fn a_client_that_does_not_finish_its_headers_is_disconnected() {
    let server = Running::start(&server_config("header_read_timeout_ms = 300\n", "")).await;
    let began = Instant::now();

    let mut stream = stalled_headers(&server).await;
    let answer = until_closed(&mut stream).await;

    assert!(began.elapsed() >= Duration::from_millis(300));
    assert!(!answer.contains("200 OK"), "{answer}");
    server.stop().await.unwrap();
}

/// A connection whose headers are not complete does not hold up a server
/// that is stopping either: it is closed when its time is over.
#[tokio::test]
async fn a_client_still_sending_its_headers_does_not_hold_up_the_shutdown() {
    let mut server = Running::start(&server_config("header_read_timeout_ms = 300\n", "")).await;
    let mut stream = stalled_headers(&server).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    server.shut_down();
    let began = Instant::now();
    until_closed(&mut stream).await;
    tokio::time::timeout(BOUND, server.stop())
        .await
        .unwrap()
        .unwrap();

    assert!(began.elapsed() < Duration::from_secs(2));
}

/// A body that does not all arrive within `body_read_timeout_ms` gets 408
/// `request_timeout` in the OpenAI shape, and the connection is closed.
#[tokio::test]
async fn a_body_that_stops_arriving_gets_408() {
    let server = Running::start(&server_config("body_read_timeout_ms = 300\n", "")).await;
    let mut stream = TcpStream::connect(server.addr).await.unwrap();
    let head = format!(
        "POST /v1/audio/transcriptions HTTP/1.1\r\nhost: zq\r\nauthorization: Bearer {KEY}\r\n\
         content-type: multipart/form-data; boundary=zq\r\ncontent-length: 500\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(b"--zq\r\n").await.unwrap();

    let answer = until_closed(&mut stream).await;

    assert!(answer.starts_with("HTTP/1.1 408"), "{answer}");
    assert!(answer.contains("\"code\":\"request_timeout\""), "{answer}");
    assert!(
        answer.contains("\"type\":\"invalid_request_error\""),
        "{answer}"
    );
    server.stop().await.unwrap();
}

/// A server with a route that starts and never ends, and the signal that it
/// has started.
async fn with_a_request_that_never_ends(extra: &str) -> (Running, Arc<Notify>) {
    let state = state(&server_config(extra, ""), &env(&[])).await;
    let started = Arc::new(Notify::new());
    let forever = {
        let started = Arc::clone(&started);
        get(move || async move {
            started.notify_one();
            std::future::pending::<&str>().await
        })
    };
    let router = app(state.clone()).route("/forever", forever);
    (Running::serve(&state, router).await, started)
}

/// After `shutdown_grace_ms` the requests still in progress are dropped
/// with their connections, and the server stops.
#[tokio::test]
async fn the_server_stops_within_the_grace_with_a_request_still_in_progress() {
    let (mut server, started) = with_a_request_that_never_ends("shutdown_grace_ms = 300\n").await;
    let in_progress = tokio::spawn(client().get(server.url("/forever")).send());
    started.notified().await;

    server.shut_down();
    let began = Instant::now();
    tokio::time::timeout(BOUND, server.stop())
        .await
        .unwrap()
        .unwrap();

    let stopped_after = began.elapsed();
    assert!(
        stopped_after >= Duration::from_millis(300),
        "{stopped_after:?}"
    );
    assert!(stopped_after < Duration::from_secs(2), "{stopped_after:?}");
    let answer = tokio::time::timeout(BOUND, in_progress).await.unwrap();
    assert!(answer.unwrap().is_err(), "the request got an answer");
}

/// A request that finishes within the grace still gets its answer.
#[tokio::test]
async fn a_request_that_finishes_within_the_grace_is_answered() {
    let state = state(&server_config("shutdown_grace_ms = 5000\n", ""), &env(&[])).await;
    let started = Arc::new(Notify::new());
    let slow = {
        let started = Arc::clone(&started);
        get(move || async move {
            started.notify_one();
            tokio::time::sleep(Duration::from_millis(200)).await;
            "done"
        })
    };
    let mut server = Running::serve(&state, app(state.clone()).route("/slow", slow)).await;
    let in_progress = tokio::spawn(client().get(server.url("/slow")).send());
    started.notified().await;

    server.shut_down();
    let response = in_progress.await.unwrap().unwrap();

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.text().await.unwrap(), "done");
    tokio::time::timeout(BOUND, server.stop())
        .await
        .unwrap()
        .unwrap();
}
