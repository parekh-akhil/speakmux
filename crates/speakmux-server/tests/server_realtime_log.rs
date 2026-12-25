//! What the log says of a live transcription. It is in a file of its own,
//! because a subscriber hears only the tests of its own thread.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_capture;
mod server_common;
mod server_live;

use serde_json::json;
use server_live::{Gateway, MODEL};
use speakmux_core::testkit::Cue;

/// The line is written at the end, with how long it was open and the time
/// to the first words, and nothing of what was said.
#[tokio::test]
async fn the_log_has_one_line_for_a_session_and_nothing_that_was_said() {
    let (captured, _guard) = server_capture::capture();
    let (gateway, _) = Gateway::of([vec![Cue::Heard(2), Cue::settled("zq-transcript")]], "").await;
    let mut client = gateway.client().await;
    client
        .update(json!({ "transcription": { "model": "listen", "prompt": "zq-prompt" } }))
        .await;
    client.next().await;
    client.audio(b"aa").await;
    client.next().await;
    assert!(
        !captured
            .lines()
            .iter()
            .any(|line| line.contains("realtime"))
    );

    client.close().await;
    gateway.row().await;

    let lines = captured.lines();
    let line = lines.iter().find(|line| line.contains("/v1/realtime"));
    let line = line.unwrap_or_else(|| panic!("{lines:?}"));
    for part in [
        "method=GET",
        "status=101",
        "live=true",
        "first_ms=",
        "model=\"listen\"",
        "attempts=1",
    ] {
        assert!(line.contains(part), "{part}: {line}");
    }
    let tried = format!("tried=\"first/{MODEL}\"");
    assert!(lines.iter().any(|line| line.contains(&tried)));
    assert!(!lines.iter().any(|line| line.contains("zq-")), "{lines:?}");
}
