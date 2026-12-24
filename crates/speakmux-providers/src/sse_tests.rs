//! The reader of server-sent events: how lines and events are cut from what
//! arrives, and what a stream that is none gives.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bytes::Bytes;
use speakmux_core::speech::{ErrorKind, http_client};
use speakmux_core::testkit::{Chunk, ChunkServer};

use super::{Event, Events, Lines, MOST_IN_EVENT, NOT_TEXT, TOO_LONG};

fn event(name: &str, data: &str) -> Event {
    Event {
        name: name.to_owned(),
        data: data.to_owned(),
    }
}

/// The events of `text` when it arrives in pieces of `size` bytes.
fn read(text: &[u8], size: usize) -> Vec<Event> {
    let mut lines = Lines::default();
    let mut found = Vec::new();
    for piece in text.chunks(size) {
        lines.held.extend_from_slice(piece);
        while let Some(event) = lines.event().unwrap() {
            found.push(event);
        }
    }
    found
}

#[test]
fn events_are_the_same_however_they_are_cut() {
    let text = "\u{feff}: hello\r\n\r\nevent: chunk\r\ndata: {\"text\":\"\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}\"}\r\n\r\n\
                id: 7\nretry: 10\ndata:one\ndata:  two\ndata\n\nevent: empty\n\nevent: last\ndata: x\n\n\
                data: never ended\n";
    let expected = [
        event(
            "chunk",
            "{\"text\":\"\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}\"}",
        ),
        event("", "one\n two\n"),
        event("last", "x"),
    ];
    for size in [1, 2, 3, 7, 4_096] {
        assert_eq!(read(text.as_bytes(), size), expected, "pieces of {size}");
    }
}

#[test]
fn an_event_that_is_not_text_or_never_ends_is_refused() {
    let mut lines = Lines::default();
    lines.held.extend_from_slice(b"data: \xff\n\n");
    assert_eq!(lines.event(), Err(NOT_TEXT));

    let mut one_line = Lines::default();
    one_line.held.resize(MOST_IN_EVENT + 1, b'x');
    assert_eq!(one_line.event(), Err(TOO_LONG));

    let mut many_lines = Lines::default();
    let line = format!("data: {}\n", "x".repeat(1024 * 1024));
    let refused = (0..20).any(|_| {
        many_lines.held.extend_from_slice(line.as_bytes());
        many_lines.event() == Err(TOO_LONG)
    });
    assert!(refused);
}

/// The events of an answer whose body is `body`.
async fn answered(body: Vec<Chunk>) -> (ChunkServer, Events) {
    let server = ChunkServer::start(200, "text/event-stream", body).await;
    let answer = http_client()
        .unwrap()
        .get(server.url())
        .send()
        .await
        .unwrap();
    (server, Events::new(answer))
}

#[tokio::test]
async fn an_answer_that_ends_gives_none_and_one_that_breaks_off_an_error() {
    let sent = || Chunk::Send(Bytes::from_static(b"data: one\n\ndata: tw"));
    let (_server, mut events) = answered(vec![sent()]).await;
    assert_eq!(events.next().await.unwrap(), Some(event("", "one")));
    assert_eq!(events.next().await.unwrap(), None);

    let (_server, mut events) = answered(vec![sent(), Chunk::Break]).await;
    assert_eq!(events.next().await.unwrap(), Some(event("", "one")));
    let error = events.next().await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Transport);
}
