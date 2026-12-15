//! A client that does not read its answers is disconnected after
//! `write_timeout_ms` without progress, so it cannot keep others out; a
//! client that reads slowly gets the whole of a large answer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::body::{Body, HttpBody};
use axum::routing::get;
use bytes::Bytes;
use hyper::body::Frame;
use server_common::{Running, client, env, server_config, state};
use speakmux_server::app;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpSocket, TcpStream};

/// A connection with a small receive buffer, so that little of an answer
/// fits between the server and a client that does not read.
async fn narrow(addr: SocketAddr) -> TcpStream {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    socket.connect(addr).await.unwrap()
}

/// With one connection allowed, a client that asks for `/health` again and
/// again and never reads holds it. It needs no key to do so. The server
/// closes it once no more of its answers can be written, and serves the
/// next client.
#[tokio::test]
async fn a_client_that_never_reads_does_not_keep_others_out() {
    let settings = "max_connections = 1\nwrite_timeout_ms = 500\nheader_read_timeout_ms = 60000\n";
    let server = Running::start(&server_config(settings, "")).await;
    let mut greedy = narrow(server.addr).await;
    let requests = b"GET /health HTTP/1.1\r\nhost: gateway\r\n\r\n".repeat(1000);
    greedy.write_all(&requests).await.unwrap();
    // Goes on asking until the server closes the connection.
    let asking = tokio::spawn(async move {
        while greedy.write_all(&requests).await.is_ok() {}
        greedy
    });

    let other = client().get(server.url("/health")).send();
    let answer = tokio::time::timeout(Duration::from_secs(30), other)
        .await
        .expect("the client that never reads kept the other out")
        .unwrap();

    assert_eq!(answer.status().as_u16(), 200);
    tokio::time::timeout(Duration::from_secs(5), asking)
        .await
        .expect("the connection of the client that never reads is still open")
        .unwrap();
    server.stop().await.unwrap();
}

const PIECE: usize = 64 * 1024;

/// A body of `0` more pieces. An answer in one piece would not do here:
/// some systems take a write of any size at once, and no write would wait.
struct Pieces(usize);

impl HttpBody for Pieces {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        if self.0 == 0 {
            return Poll::Ready(None);
        }
        self.0 -= 1;
        let piece = Bytes::from_static(&[b'a'; PIECE]);
        Poll::Ready(Some(Ok(Frame::data(piece))))
    }
}

/// The limit is on the time without progress, not on the time of the whole
/// answer: a client that takes several times `write_timeout_ms` to read a
/// large answer gets all of it.
#[tokio::test]
async fn a_slow_reader_gets_the_whole_of_a_large_answer() {
    const COUNT: usize = 384;
    let timeout = Duration::from_millis(1000);
    let settings = format!("write_timeout_ms = {}\n", timeout.as_millis());
    let state = state(&server_config(&settings, ""), &env(&[])).await;
    let router = app(state.clone()).route("/large", get(|| async { Body::new(Pieces(COUNT)) }));
    let server = Running::serve(&state, router).await;
    let mut stream = narrow(server.addr).await;
    // Over HTTP/1.0 the body comes as it is, without chunk sizes.
    let request = b"GET /large HTTP/1.0\r\nhost: gateway\r\n\r\n";
    stream.write_all(request).await.unwrap();
    let began = Instant::now();

    let mut answer = Vec::new();
    let mut buffer = vec![0; PIECE];
    loop {
        let count = stream.read(&mut buffer).await.unwrap();
        if count == 0 {
            break;
        }
        answer.extend_from_slice(&buffer[..count]);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let head = answer.windows(4).position(|bytes| bytes == b"\r\n\r\n");
    let body = &answer[head.unwrap() + 4..];
    assert_eq!(body.len(), COUNT * PIECE);
    let took = began.elapsed();
    assert!(took > 3 * timeout, "the client was not slow: {took:?}");
    server.stop().await.unwrap();
}
