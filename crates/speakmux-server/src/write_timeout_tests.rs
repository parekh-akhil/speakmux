//! The time limit of a write, over an in-memory pipe and a clock the tests
//! move, so every time is exact.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex};
use tokio::time::Instant;

use super::*;

const LIMIT: Duration = Duration::from_secs(1);

/// A connection whose pipe holds 4 bytes, and the client's end of it.
fn connection() -> (WriteTimeout<DuplexStream>, DuplexStream) {
    let (server, client) = duplex(4);
    (WriteTimeout::new(server, LIMIT), client)
}

#[tokio::test(start_paused = true)]
async fn a_write_nobody_reads_fails_once_the_limit_is_over() {
    let (mut server, _client) = connection();
    let began = Instant::now();

    let error = server.write_all(b"more than four").await.unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    let took = began.elapsed();
    assert!(
        took >= LIMIT && took < LIMIT + Duration::from_millis(10),
        "{took:?}"
    );
}

/// The same for a write of several slices, which is how hyper writes a head
/// and a body together.
#[tokio::test(start_paused = true)]
async fn a_vectored_write_nobody_reads_fails_too() {
    let (mut server, _client) = connection();
    server.write_all(b"full").await.unwrap();
    assert!(server.is_write_vectored());

    let slices = [io::IoSlice::new(b"head"), io::IoSlice::new(b"body")];
    let error = server.write_vectored(&slices).await.unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
}

/// Each byte the client takes starts the time again: an answer read one
/// byte at a time, each just within the limit, arrives whole long after the
/// limit.
#[tokio::test(start_paused = true)]
async fn every_bit_of_progress_starts_the_time_again() {
    let (mut server, mut client) = connection();
    let began = Instant::now();
    let reading = tokio::spawn(async move {
        let mut read = Vec::new();
        for _ in 0..50 {
            tokio::time::sleep(LIMIT - Duration::from_millis(10)).await;
            read.push(client.read_u8().await.unwrap());
        }
        read
    });

    server.write_all(&[7; 50]).await.unwrap();

    assert_eq!(reading.await.unwrap(), [7; 50]);
    assert!(began.elapsed() > 40 * LIMIT);
}

/// Time in which nothing is written does not count: not before a write, and
/// not after one that had to wait.
#[tokio::test(start_paused = true)]
async fn an_idle_connection_is_left_alone() {
    let (mut server, mut client) = connection();
    let mut buffer = [0; 8];
    for _ in 0..3 {
        tokio::time::sleep(10 * LIMIT).await;
        let reading = async {
            tokio::time::sleep(LIMIT / 2).await;
            client.read_exact(&mut buffer).await.unwrap();
        };
        let (written, ()) = tokio::join!(server.write_all(b"8 bytes!"), reading);
        written.unwrap();
        assert_eq!(&buffer, b"8 bytes!");
    }
}
