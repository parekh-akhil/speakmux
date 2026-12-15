//! What is thrown away of a body that is not read, and for how long.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};

use hyper::body::Frame;

use super::*;

const PIECE: usize = 64 * 1024;

/// A body of `left` pieces, always ready, that counts the pieces taken.
struct Pieces {
    left: usize,
    taken: Arc<AtomicUsize>,
}

impl HttpBody for Pieces {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        if self.left == 0 {
            return Poll::Ready(None);
        }
        self.left -= 1;
        self.taken.fetch_add(1, Ordering::Relaxed);
        let piece = Bytes::from_static(&[b'x'; PIECE]);
        Poll::Ready(Some(Ok(Frame::data(piece))))
    }
}

fn pieces(left: usize) -> (Body, Arc<AtomicUsize>) {
    let taken = Arc::new(AtomicUsize::new(0));
    let body = Body::new(Pieces {
        left,
        taken: Arc::clone(&taken),
    });
    (body, taken)
}

/// No count of bytes ends the reading: 2 GiB, more than any
/// `max_request_bytes`, are read to the end.
#[tokio::test]
async fn a_body_of_any_size_is_read_to_its_end_within_the_time() {
    let (body, taken) = pieces(32 * 1024);

    discard(body, Duration::from_secs(60)).await;

    assert_eq!(taken.load(Ordering::Relaxed), 32 * 1024);
}

/// The time ends the reading even of a body that never makes it wait.
#[tokio::test]
async fn a_body_without_an_end_is_read_until_the_time_is_over() {
    let (body, taken) = pieces(usize::MAX);
    let time = Duration::from_millis(100);
    let began = Instant::now();

    discard(body, time).await;

    let took = began.elapsed();
    assert!(took >= time && took < 20 * time, "{took:?}");
    assert!(taken.load(Ordering::Relaxed) > 0);
}

#[tokio::test]
async fn an_answer_closes_the_connection_only_when_a_body_is_left() {
    let close = |body| {
        let response = unread("done".into_response(), body, Duration::from_millis(1));
        response.headers().contains_key(header::CONNECTION)
    };

    assert!(!close(Body::empty()));
    assert!(close(pieces(1).0));
}
