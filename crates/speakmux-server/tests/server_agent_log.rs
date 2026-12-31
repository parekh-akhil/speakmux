//! What the log says of a conversation with a voice agent. It is in a file of
//! its own, because a subscriber hears only the tests of its own thread.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_capture;
mod server_common;
mod server_live;
mod server_talk;

use std::sync::Arc;

use server_talk::{gateway, model, speech, talk, until, writes};
use speakmux_core::testkit::{Cue, ScriptedLive, ScriptedSpeech};

/// Each phrase and each piece of speech is a row of the usage log, as an app
/// would have made it, and the log says nothing of what was said.
#[tokio::test]
async fn the_log_has_each_part_and_nothing_that_was_said() {
    let (captured, _guard) = server_capture::capture();
    let hear = Arc::new(ScriptedLive::new([vec![
        Cue::Heard(2),
        Cue::phrase("zq-heard"),
    ]]));
    let speak = Arc::new(ScriptedSpeech::always(vec![speech()]));
    let model = model([writes(&["zq-answered it."])]).await;
    let gateway = gateway(hear, &speak, &model).await;
    let mut client = talk(&gateway).await;
    client.audio(b"aa").await;
    until(&mut client, "response.done").await;
    client.close().await;

    let mut items = Vec::new();
    for _ in 0..100 {
        let page = gateway.read("/activity").await;
        items = page["items"].as_array().unwrap().clone();
        let over = |line: &String| line.contains("model=\"helper\"");
        if items.len() == 2 && captured.lines().iter().any(over) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    eprintln!("{:#?}", captured.lines());
    let mut rows: Vec<_> = items
        .iter()
        .map(|item| {
            let text = |field: &str| item[field].as_str().unwrap().to_owned();
            (text("side"), text("route"), text("outcome"))
        })
        .collect();
    rows.sort();
    let row = |side: &str, route: &str| (side.to_owned(), route.to_owned(), "ok".to_owned());
    assert_eq!(
        rows,
        [row("stt", "listen"), row("tts", "speak")],
        "{items:?}"
    );

    let lines = captured.lines();
    let session = lines.iter().find(|line| line.contains("model=\"helper\""));
    let session = session.unwrap_or_else(|| panic!("{lines:?}"));
    assert!(session.contains("status=101") && session.contains("attempts=0"));
    assert!(!lines.iter().any(|line| line.contains("zq-")), "{lines:?}");
}
