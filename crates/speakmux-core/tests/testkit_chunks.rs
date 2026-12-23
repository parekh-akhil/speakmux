//! The server that answers in timed pieces, seen by the gateway's client.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use bytes::Bytes;
use speakmux_core::speech::http_client;
use speakmux_core::testkit::{Chunk, ChunkServer};

#[tokio::test]
async fn pieces_arrive_apart_and_in_order() {
    let pause = Duration::from_millis(300);
    let body = vec![
        Chunk::Send(Bytes::from_static(b"one")),
        Chunk::Wait(pause),
        Chunk::Send(Bytes::from_static(b"two")),
    ];
    let server = ChunkServer::start(200, "audio/wav", body).await;
    let request = http_client()
        .unwrap()
        .post(server.url())
        .body("some text");

    let mut answer = request.send().await.unwrap();

    assert_eq!(answer.headers()["content-type"], "audio/wav");
    assert_eq!(answer.chunk().await.unwrap().unwrap(), "one");
    let first = Instant::now();
    assert_eq!(answer.chunk().await.unwrap().unwrap(), "two");
    assert!(first.elapsed() >= pause / 2, "{:?}", first.elapsed());
    assert_eq!(answer.chunk().await.unwrap(), None);
}

#[tokio::test]
async fn a_break_is_an_error_and_not_the_end() {
    let body = vec![Chunk::Send(Bytes::from_static(b"one")), Chunk::Break];
    let server = ChunkServer::start(200, "audio/wav", body).await;

    let mut answer = http_client()
        .unwrap()
        .get(server.url())
        .send()
        .await
        .unwrap();

    assert_eq!(answer.chunk().await.unwrap().unwrap(), "one");
    assert!(answer.chunk().await.is_err());
}
