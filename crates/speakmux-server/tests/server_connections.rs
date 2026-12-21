//! What a connection sees at the edges: at most `max_connections` are
//! served at once, an answer given before a body is read whole reaches a
//! client that is still sending it, and a route that takes no body answers
//! without one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use server_common::{KEY, KEY_VARIABLE, Running};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedWriteHalf;

/// A gateway with a body limit of 1 MiB and `settings` in `[server]`.
fn gateway(settings: &str) -> String {
    format!(
        "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = 1048576\n{settings}\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n"
    )
}

const HEALTH: &[u8] = b"GET /health HTTP/1.1\r\nhost: gateway\r\n\r\n";

/// Reads from `stream` until what was read holds `{"status":"ok"}`.
async fn read_health(stream: &mut TcpStream) -> String {
    let mut read = Vec::new();
    let mut buffer = [0; 1024];
    while !String::from_utf8_lossy(&read).contains("{\"status\":\"ok\"}") {
        let count = stream.read(&mut buffer).await.unwrap();
        assert!(count > 0, "the connection closed before the answer");
        read.extend_from_slice(&buffer[..count]);
    }
    String::from_utf8(read).unwrap()
}

/// A connection that has been served one request and stays open.
async fn served(addr: SocketAddr) -> TcpStream {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream.write_all(HEALTH).await.unwrap();
    let answer = read_health(&mut stream).await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    stream
}

#[tokio::test]
async fn a_connection_over_max_connections_waits_until_one_closes() {
    let server = Running::start(&gateway(
        "max_connections = 2\nheader_read_timeout_ms = 60000\n",
    ))
    .await;
    let first = served(server.addr).await;
    let _second = served(server.addr).await;

    let mut third = TcpStream::connect(server.addr).await.unwrap();
    third.write_all(HEALTH).await.unwrap();
    let mut buffer = [0; 64];
    let waited = tokio::time::timeout(Duration::from_millis(500), third.read(&mut buffer)).await;
    assert!(waited.is_err(), "the third connection was served at once");

    drop(first);
    let answer = tokio::time::timeout(Duration::from_secs(5), read_health(&mut third))
        .await
        .expect("the third connection was not served after one closed");
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    server.stop().await.unwrap();
}

/// Writes `total` bytes of `x` to `writer` in chunks, as a body, until done
/// or the connection fails, then keeps the connection open.
async fn send_body(mut writer: OwnedWriteHalf, total: usize, chunked: bool) {
    let piece = vec![b'x'; 64 * 1024];
    let mut sent = 0;
    while sent < total {
        let size = piece.len().min(total - sent);
        let framed = if chunked {
            let mut framed = format!("{size:x}\r\n").into_bytes();
            framed.extend_from_slice(&piece[..size]);
            framed.extend_from_slice(b"\r\n");
            framed
        } else {
            piece[..size].to_vec()
        };
        if writer.write_all(&framed).await.is_err() {
            return;
        }
        sent += size;
    }
    // Dropping the writer would end the body early; it is kept until the
    // task is aborted.
    std::future::pending::<()>().await;
}

/// [`upload_to`] for a speech request with the gateway key.
async fn upload(addr: SocketAddr, framing: &str, total: usize, chunked: bool) -> String {
    let request = format!("POST /v1/audio/speech HTTP/1.1\r\nauthorization: Bearer {KEY}\r\n");
    upload_to(addr, &request, framing, total, chunked).await
}

/// Sends a request whose first lines are `request`, with `framing` as its
/// body header and a body of `total` bytes, written while the answer is
/// read. Returns what was read before the connection ended, in lower case.
async fn upload_to(
    addr: SocketAddr,
    request: &str,
    framing: &str,
    total: usize,
    chunked: bool,
) -> String {
    let stream = TcpStream::connect(addr).await.unwrap();
    let (mut reader, mut writer) = stream.into_split();
    let head =
        format!("{request}host: gateway\r\ncontent-type: application/json\r\n{framing}\r\n\r\n");
    writer.write_all(head.as_bytes()).await.unwrap();
    let writing = tokio::spawn(send_body(writer, total, chunked));
    let mut answer = Vec::new();
    let mut buffer = [0; 4096];
    let reading = async {
        // A reset ends the answer as an end of file would.
        while let Ok(count) = reader.read(&mut buffer).await {
            if count == 0 {
                break;
            }
            answer.extend_from_slice(&buffer[..count]);
        }
    };
    tokio::time::timeout(Duration::from_secs(10), reading)
        .await
        .expect("the connection was not closed");
    writing.abort();
    String::from_utf8_lossy(&answer).to_ascii_lowercase()
}

#[tokio::test]
async fn a_413_reaches_a_client_still_sending_a_large_body() {
    let server = Running::start(&gateway("")).await;
    let total = 8 * 1024 * 1024;

    let declared = upload(
        server.addr,
        &format!("content-length: {total}"),
        total,
        false,
    )
    .await;
    let chunked = upload(server.addr, "transfer-encoding: chunked", total, true).await;

    for answer in [declared, chunked] {
        assert!(answer.starts_with("http/1.1 413"), "{answer}");
        assert!(answer.contains("\r\nconnection: close\r\n"), "{answer}");
        assert!(answer.contains("\"code\":\"input_too_large\""), "{answer}");
    }
    server.stop().await.unwrap();
}

#[tokio::test]
async fn a_408_closes_the_connection() {
    let server = Running::start(&gateway("body_read_timeout_ms = 300\n")).await;

    // The body is declared and never sent.
    let answer = upload(server.addr, "content-length: 100", 0, false).await;

    assert!(answer.starts_with("http/1.1 408"), "{answer}");
    assert!(answer.contains("\r\nconnection: close\r\n"), "{answer}");
    assert!(answer.contains("\"code\":\"request_timeout\""), "{answer}");
    server.stop().await.unwrap();
}

/// A body whose chunks cannot be read gets 400, and as nothing more can be
/// read from its connection, the answer says that it closes.
#[tokio::test]
async fn a_400_for_broken_chunks_closes_the_connection() {
    let server = Running::start(&gateway("")).await;
    let request = format!("POST /v1/audio/speech HTTP/1.1\r\nauthorization: Bearer {KEY}\r\n");
    // The first chunk of the body is `broken`, which is no size.
    let framing = "transfer-encoding: chunked\r\n\r\nbroken";

    let answer = upload_to(server.addr, &request, framing, 0, false).await;

    assert!(answer.starts_with("http/1.1 400"), "{answer}");
    assert!(answer.contains("\r\nconnection: close\r\n"), "{answer}");
    assert!(answer.contains("\"code\":\"invalid_request\""), "{answer}");
    server.stop().await.unwrap();
}

/// A request without a valid key is refused before its body is read, and a
/// client that writes its whole body first still sees why.
#[tokio::test]
async fn a_401_reaches_a_client_still_sending_a_large_body() {
    let server = Running::start(&gateway("")).await;
    let total = 8 * 1024 * 1024;
    let length = format!("content-length: {total}");

    for key in ["", "authorization: Bearer zq-someone-else\r\n"] {
        let request = format!("POST /v1/audio/speech HTTP/1.1\r\n{key}");
        let declared = upload_to(server.addr, &request, &length, total, false).await;
        let chunked = "transfer-encoding: chunked";
        let chunked = upload_to(server.addr, &request, chunked, total, true).await;
        for answer in [declared, chunked] {
            assert!(answer.starts_with("http/1.1 401"), "{answer}");
            assert!(answer.contains("\r\nconnection: close\r\n"), "{answer}");
            assert!(answer.contains("\"code\":\"invalid_api_key\""), "{answer}");
        }
    }
    server.stop().await.unwrap();
}

/// The answer to `head`, the start of a request, sent as it is, and whether
/// the server closed the connection: what was read until it did, or until
/// nothing came for two seconds.
async fn answer_to(addr: SocketAddr, head: &[u8]) -> (String, bool) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream.write_all(head).await.unwrap();
    let mut answer = Vec::new();
    let mut buffer = [0; 4096];
    let closed = loop {
        let reading = stream.read(&mut buffer);
        match tokio::time::timeout(Duration::from_secs(2), reading).await {
            Err(_) => break false,
            Ok(Ok(0) | Err(_)) => break true,
            Ok(Ok(count)) => answer.extend_from_slice(&buffer[..count]),
        }
    };
    (String::from_utf8_lossy(&answer).into_owned(), closed)
}

/// A request whose headers are long, such as one with a large token, is
/// served; one that has sent 64 KiB of headers without ending them gets a
/// bare 431 at once, so a client cannot fill the memory with headers.
#[tokio::test]
async fn request_headers_are_held_to_64_kib() {
    let server = Running::start(&gateway("")).await;
    let start = "GET /health HTTP/1.1\r\nhost: gateway\r\nauthorization: Bearer ";
    let token = |size: usize| "x".repeat(size - start.len());

    let long = format!("{start}{}\r\n\r\n", token(60 * 1024));
    let (served, closed) = answer_to(server.addr, long.as_bytes()).await;
    let unfinished = format!("{start}{}", token(64 * 1024));
    let (refused, refused_closed) = answer_to(server.addr, unfinished.as_bytes()).await;

    assert!(served.starts_with("HTTP/1.1 200"), "{served}");
    assert!(!closed);
    assert!(refused.starts_with("HTTP/1.1 431"), "{refused}");
    assert!(refused.ends_with("\r\n\r\n"), "no body: {refused}");
    assert!(refused_closed);
    server.stop().await.unwrap();
}

/// What is not HTTP gets a bare 400 from the connection itself, before the
/// application: no routing header and no body.
#[tokio::test]
async fn a_request_that_is_not_http_gets_a_bare_400() {
    let server = Running::start(&gateway("")).await;

    let (answer, closed) = answer_to(server.addr, b"zq not http\r\n\r\n").await;

    assert!(answer.starts_with("HTTP/1.1 400"), "{answer}");
    assert!(answer.ends_with("\r\n\r\n"), "no body: {answer}");
    assert!(!answer.contains("x-speakmux-attempts"), "{answer}");
    assert!(closed);
    server.stop().await.unwrap();
}

/// A body of exactly `max_request_bytes` is read whole: the answer is about
/// what it holds. The limit on headers is no limit on
/// the body.
#[tokio::test]
async fn a_body_far_larger_than_the_header_limit_is_read_whole() {
    let server = Running::start(&gateway("")).await;
    let total = 1024 * 1024;
    let framing = format!("connection: close\r\ncontent-length: {total}");

    let answer = upload(server.addr, &framing, total, false).await;

    assert!(answer.starts_with("http/1.1 400"), "{answer}");
    assert!(
        answer.contains("the request body is not valid json"),
        "{answer}"
    );
    server.stop().await.unwrap();
}

/// Without a body there is nothing left to read: the connection stays open
/// for the next request.
#[tokio::test]
async fn a_401_for_a_request_without_a_body_keeps_the_connection() {
    let server = Running::start(&gateway("")).await;
    let mut stream = TcpStream::connect(server.addr).await.unwrap();

    stream
        .write_all(b"GET /v1/models HTTP/1.1\r\nhost: gateway\r\n\r\n")
        .await
        .unwrap();
    stream.write_all(HEALTH).await.unwrap();
    let answers = read_health(&mut stream).await;

    assert!(answers.starts_with("HTTP/1.1 401"), "{answers}");
    assert!(answers.contains("HTTP/1.1 200"), "{answers}");
    assert!(!answers.contains("connection: close"), "{answers}");
    server.stop().await.unwrap();
}

/// The rest of a refused body is read for a bounded time, however long the
/// client goes on sending: `body_read_timeout_ms` when that is under a
/// second.
///
/// The exact time is pinned without a network in the unit tests of the body
/// (`body_tests.rs`). This test checks it end to end, over a socket: the
/// connection is not closed before the drain time, and it is closed while
/// the client is still sending, long before the client would give up
/// ([`upload_to`] waits 10 seconds). A drain without an end would never close
/// it. The bound is wide because a slow, busy test machine (the Intel Mac of
/// CI took 3.3 and 5.2 seconds, where Linux takes 0.3) can delay the close;
/// it says nothing about the drain time itself. The test runs on two threads,
/// so that the client's endless writing and the server do not take turns on
/// one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_that_never_stops_sending_is_cut_off_after_the_drain_time() {
    let server = Running::start(&gateway("body_read_timeout_ms = 300\n")).await;
    let endless = usize::MAX / 2;
    let began = Instant::now();

    let answer = upload(
        server.addr,
        &format!("content-length: {endless}"),
        endless,
        false,
    )
    .await;

    let took = began.elapsed();
    assert!(answer.starts_with("http/1.1 413"), "{answer}");
    assert!(took >= Duration::from_millis(300), "{took:?}");
    assert!(took < Duration::from_secs(8), "{took:?}");
    server.stop().await.unwrap();
}

/// A route that takes no body answers before any of it has come, so it
/// cannot have waited for it or kept it. The body is declared and never
/// sent: a server that read it first would answer 408 once
/// `body_read_timeout_ms` is over.
#[tokio::test]
async fn a_route_that_takes_no_body_answers_without_reading_one() {
    let server = Running::start(&gateway("body_read_timeout_ms = 300\n")).await;
    let with_key = format!("authorization: Bearer {KEY}\r\n");
    let cases = [
        ("GET /health", "", "200"),
        ("HEAD /health", "", "200"),
        ("POST /health", "", "405"),
        ("GET /v1/models", with_key.as_str(), "200"),
        ("GET /v1/models/zq-nothing", with_key.as_str(), "404"),
        ("GET /v1/audio/voices?model=zq", with_key.as_str(), "404"),
        ("GET /v1/audio/speech", with_key.as_str(), "405"),
        ("POST /v1/zq-nothing", with_key.as_str(), "404"),
    ];

    for (line, key, status) in cases {
        for framing in ["content-length: 1000000", "transfer-encoding: chunked"] {
            let request = format!("{line} HTTP/1.1\r\n{key}");
            let answer = upload_to(server.addr, &request, framing, 0, false).await;
            let expected = format!("http/1.1 {status}");
            assert!(answer.starts_with(&expected), "{line} {framing}: {answer}");
            assert!(answer.contains("\r\nconnection: close\r\n"), "{answer}");
        }
    }
    server.stop().await.unwrap();
}

/// A body far over `max_request_bytes`, sent in chunks to `/health`, is not
/// held to the limit, since none of it is kept: the answer is the health.
#[tokio::test]
async fn a_large_body_sent_to_health_is_thrown_away() {
    let server = Running::start(&gateway("")).await;
    let request = "GET /health HTTP/1.1\r\n";
    let total = 8 * 1024 * 1024;

    let chunked = "transfer-encoding: chunked";
    let answer = upload_to(server.addr, request, chunked, total, true).await;

    assert!(answer.starts_with("http/1.1 200"), "{answer}");
    assert!(answer.contains("{\"status\":\"ok\"}"), "{answer}");
    server.stop().await.unwrap();
}
