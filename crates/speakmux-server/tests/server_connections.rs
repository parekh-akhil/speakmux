//! What a connection sees at the edges: at most `max_connections` are
//! served at once, and an answer refusing a body before it is read whole
//! reaches a client that is still sending it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use std::net::SocketAddr;
use std::time::Duration;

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

/// Sends a speech request with `framing` as its body header and a body of
/// `total` bytes, written while the answer is read. Returns what was read
/// before the connection ended, in lower case.
async fn upload(addr: SocketAddr, framing: &str, total: usize, chunked: bool) -> String {
    let stream = TcpStream::connect(addr).await.unwrap();
    let (mut reader, mut writer) = stream.into_split();
    let head = format!(
        "POST /v1/audio/speech HTTP/1.1\r\nhost: gateway\r\nauthorization: Bearer {KEY}\r\n\
         content-type: application/json\r\n{framing}\r\n\r\n"
    );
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
