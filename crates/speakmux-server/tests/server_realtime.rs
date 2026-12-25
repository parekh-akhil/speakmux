//! Live transcription through a gateway on a real port: the events of a
//! session, who ends a phrase, fallback, breaks and the row that is kept.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_live;

use std::sync::Arc;

use serde_json::{Value, json};
use server_live::{Gateway, MODEL};
use speakmux_core::speech::{ErrorKind, LiveEvent, Phrase, Turns, Word};
use speakmux_core::testkit::{Cue, ScriptedLive};

/// The settings of a client that ends its phrases itself.
fn by_hand() -> Value {
    json!({ "format": { "type": "audio/pcm", "rate": 16_000 }, "turn_detection": null })
}

#[tokio::test]
async fn words_come_while_the_client_speaks_and_a_commit_ends_the_phrase() {
    let word = Word {
        word: "hello".to_owned(),
        start: 0.1,
        end: 0.4,
    };
    let done = LiveEvent::Phrase(Phrase {
        text: "hello there".to_owned(),
        words: vec![word],
        language: Some("en".to_owned()),
        committed: true,
    });
    let (gateway, script) = Gateway::of(
        [vec![
            Cue::Heard(4),
            Cue::Say(LiveEvent::SpeechStarted { at: 0.12 }),
            Cue::partial("hel"),
            Cue::settled("hello"),
            Cue::Commits(1),
            Cue::settled(" there"),
            Cue::Say(done),
        ]],
        "",
    )
    .await;
    let mut client = gateway.client().await;
    let mut asked = by_hand();
    asked["transcription"] = json!({ "model": "listen", "language": "en", "prompt": "Priya" });
    client.update(asked).await;

    let updated = client.next().await;
    assert_eq!(updated["type"], "session.updated");
    let input = &updated["session"]["audio"]["input"];
    assert_eq!(input["format"]["rate"], 16_000);
    assert_eq!(input["transcription"]["model"], "listen");
    assert_eq!(input["turn_detection"], Value::Null);
    let said = &updated["speakmux"];
    assert_eq!(said["provider"], "first");
    assert_eq!(said["model"], MODEL);
    assert_eq!(said["attempts"], format!("first/{MODEL} ok"));
    assert_eq!(said["language"], "en");

    client.audio(b"aabb").await;
    let started = client.next().await;
    assert_eq!(started["type"], "input_audio_buffer.speech_started");
    assert_eq!(started["audio_start_ms"], 120);
    let item = started["item_id"].clone();
    let partial = client.next().await;
    assert_eq!(partial["type"], "speakmux.transcript.partial");
    assert_eq!(partial["transcript"], "hel");
    let delta = client.next().await;
    assert_eq!(
        delta["type"],
        "conversation.item.input_audio_transcription.delta"
    );
    assert_eq!(delta["delta"], "hello");
    assert_eq!(delta["content_index"], 0);
    client.commit().await;
    let committed = client.next().await;
    assert_eq!(committed["type"], "input_audio_buffer.committed");
    assert_eq!(committed["previous_item_id"], Value::Null);
    let last = client.next().await;
    assert_eq!(last["delta"], " there");
    let completed = client.next().await;
    assert_eq!(
        completed["type"],
        "conversation.item.input_audio_transcription.completed"
    );
    assert_eq!(completed["transcript"], "hello there");
    assert_eq!(completed["speakmux"]["start"], 0.1);
    assert_eq!(completed["speakmux"]["end"], 0.4);
    assert_eq!(completed["speakmux"]["language"], "en");
    assert_eq!(completed["speakmux"]["words"][0]["word"], "hello");
    for event in [&partial, &delta, &committed, &last, &completed] {
        assert_eq!(event["item_id"], item, "{event}");
        assert!(event["event_id"].as_str().unwrap().starts_with("event_"));
    }
    client.close().await;

    let request = &script.requests()[0];
    assert_eq!(request.model, MODEL);
    assert_eq!(request.language.as_deref(), Some("en"));
    assert_eq!(request.prompt.as_deref(), Some("Priya"));
    assert_eq!(request.turns, Turns::Committed);
    let sent = &script.sent()[0];
    assert_eq!(sent.audio, b"aabb");
    assert!(sent.finished && sent.closed);
    let (row, attempts) = gateway.row().await;
    assert_eq!(row["outcome"], "ok");
    assert_eq!(row["status"], 101);
    assert_eq!(row["live"], true);
    assert_eq!(row["side"], "stt");
    assert_eq!(row["service"], "first");
    assert_eq!(row["language"], "en");
    assert_eq!(row["audio_seconds"], 0.000_125);
    assert!(row["first_ms"].as_u64().unwrap() < 5_000, "{row}");
    assert_eq!(attempts.len(), 1);
}

/// With `server_vad` the provider ends a phrase, which is committed for the
/// client; one with no words is not worth an event.
#[tokio::test]
async fn a_pause_ends_a_phrase_and_the_next_one_has_an_id_of_its_own() {
    let (gateway, script) = Gateway::of(
        [vec![
            Cue::Heard(2),
            Cue::phrase("one"),
            Cue::phrase(""),
            Cue::phrase("two"),
        ]],
        "",
    )
    .await;
    let mut client = gateway.client().await.ready(json!({})).await;

    client.audio(b"aa").await;

    let mut events = Vec::new();
    for _ in 0..4 {
        events.push(client.next().await);
    }
    let of = |at: usize, name: &str| events[at][name].clone();
    assert_eq!(of(0, "type"), "input_audio_buffer.committed");
    assert_eq!(of(1, "transcript"), "one");
    assert_eq!(of(1, "item_id"), of(0, "item_id"));
    assert_eq!(of(2, "previous_item_id"), of(0, "item_id"));
    assert_eq!(of(3, "transcript"), "two");
    assert_eq!(of(3, "item_id"), of(2, "item_id"));
    assert_eq!(
        script.requests()[0].turns,
        Turns::Detected {
            silence_ms: Some(500),
            optional: true,
        }
    );
    client.close().await;
}

#[tokio::test]
async fn a_commit_without_speech_gets_one_empty_transcript() {
    let (gateway, _) = Gateway::of([vec![Cue::Commits(1), Cue::committed("")]], "").await;
    let mut client = gateway.client().await.ready(by_hand()).await;

    client.commit().await;
    assert_eq!(client.error().await, "invalid_request", "no audio came");
    client.audio(b"aa").await;
    client.commit().await;
    let committed = client.next().await;
    let completed = client.next().await;

    assert_eq!(completed["transcript"], "");
    assert_eq!(completed["item_id"], committed["item_id"]);
    client.commit().await;
    assert_eq!(client.error().await, "invalid_request");
    client.close().await;
}

/// What is said while the first target fails and the second opens reaches
/// the second, in order.
#[tokio::test]
async fn the_chain_falls_back_and_no_audio_is_lost() {
    let first = Arc::new(ScriptedLive::new([vec![
        Cue::wait(300),
        Cue::fail(ErrorKind::Upstream),
    ]]));
    let second = Arc::new(ScriptedLive::new([vec![
        Cue::wait(300),
        Cue::Commits(1),
        Cue::committed("hello"),
    ]]));
    let gateway = Gateway::start([&first, &second], "", "").await;
    let mut client = gateway.client().await;
    client.update(by_hand()).await;
    client.audio(b"aabb").await;
    client.commit().await;
    client.audio(b"ccdd").await;

    assert_eq!(
        client.next().await["type"],
        "input_audio_buffer.committed",
        "a commit is heard while the session opens"
    );
    let updated = client.next().await;
    assert_eq!(updated["speakmux"]["provider"], "second");
    assert_eq!(
        updated["speakmux"]["attempts"],
        format!("first/{MODEL} provider_error, second/{MODEL} ok")
    );
    assert_eq!(client.next().await["transcript"], "hello");
    second.wait_for(|sent| sent.audio.len() == 8).await;
    assert_eq!(second.sent()[0].audio, b"aabbccdd");
    client.close().await;
    let (row, attempts) = gateway.row().await;
    assert_eq!(row["service"], "second");
    assert_eq!(attempts.len(), 2);
}

#[tokio::test]
async fn when_no_target_opens_the_client_is_told_and_the_session_closes() {
    let refuses = || Arc::new(ScriptedLive::new([vec![Cue::fail(ErrorKind::Auth)]]));
    let gateway = Gateway::start([&refuses(), &refuses()], "", "").await;
    let mut client = gateway.client().await;
    client.update(by_hand()).await;

    assert_eq!(client.error().await, "provider_auth");
    assert_eq!(client.closed().await, 1011);

    let (row, attempts) = gateway.row().await;
    assert_eq!(row["outcome"], "provider_auth");
    assert_eq!(row["service"], Value::Null);
    assert_eq!(row["cost_usd"], Value::Null);
    assert_eq!(attempts.len(), 2);
}

/// The session is over once nobody goes on with it.
#[tokio::test]
async fn a_provider_that_breaks_off_ends_the_session_with_an_error() {
    let refuses = || vec![Cue::fail(ErrorKind::Auth)];
    let first = Arc::new(ScriptedLive::new([
        vec![
            Cue::Heard(2),
            Cue::settled("he"),
            Cue::fail(ErrorKind::Transport),
        ],
        refuses(),
    ]));
    let second = Arc::new(ScriptedLive::new([refuses()]));
    let gateway = Gateway::start([&first, &second], "", "").await;
    let mut client = gateway.client().await.ready(by_hand()).await;

    client.audio(b"aa").await;

    assert_eq!(client.next().await["delta"], "he");
    let error = client.next().await;
    assert_eq!(error["error"]["code"], "provider_error");
    assert!(!error.to_string().contains("scripted"), "{error}");
    assert_eq!(client.closed().await, 1011);
    let (row, attempts) = gateway.row().await;
    assert_eq!(row["outcome"], "stream_broken");
    assert_eq!(row["service"], "first");
    assert_eq!(attempts.len(), 3);
}

/// Another provider goes on with the phrase, the client is told who, and
/// each of the two has a row with what it heard.
#[tokio::test]
async fn a_session_that_breaks_goes_on_with_the_next_provider() {
    let first = Arc::new(ScriptedLive::new([
        vec![
            Cue::Heard(4),
            Cue::settled("he"),
            Cue::fail(ErrorKind::Transport),
        ],
        vec![Cue::fail(ErrorKind::Auth)],
    ]));
    let second = Arc::new(ScriptedLive::new([vec![
        Cue::Commits(1),
        Cue::settled("hello"),
        Cue::committed("hello"),
    ]]));
    let gateway = Gateway::start([&first, &second], "", "").await;
    let mut client = gateway.client().await.ready(by_hand()).await;

    client.audio(b"aabb").await;
    let delta = client.next().await;
    assert_eq!(delta["delta"], "he");
    client.commit().await;

    let mut told = Vec::new();
    while told.len() < 4 {
        told.push(client.next().await);
    }
    told.sort_by_key(|event| event["type"] != "input_audio_buffer.committed");
    let [committed, updated, partial, completed] = told.try_into().unwrap();
    assert_eq!(committed["item_id"], delta["item_id"]);
    assert_eq!(updated["type"], "session.updated");
    assert_eq!(updated["speakmux"]["provider"], "second");
    assert_eq!(
        updated["session"]["audio"]["input"]["turn_detection"],
        Value::Null
    );
    assert_eq!(partial["type"], "speakmux.transcript.partial");
    assert_eq!(partial["transcript"], "hello");
    assert_eq!(completed["transcript"], "hello");
    assert_eq!(completed["item_id"], delta["item_id"]);
    client.close().await;

    assert_eq!(second.sent()[0].audio, b"aabb");
    let (row, attempts) = gateway.row().await;
    assert_eq!(
        (&row["service"], &row["outcome"]),
        (&json!("second"), &json!("ok"))
    );
    assert_eq!(attempts.len(), 2);
    let page = gateway.read("/activity").await;
    let rows = page["items"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["service"], "first");
    assert_eq!(rows[1]["outcome"], "stream_broken");
}

/// What cannot be used gets an error that repeats the client's own id, and
/// the session goes on.
#[tokio::test]
async fn a_wrong_message_gets_an_error_and_the_session_goes_on() {
    let (gateway, script) = Gateway::of([vec![Cue::Heard(2), Cue::settled("still")]], "").await;
    let mut client = gateway.client().await;
    client.audio(b"aa").await;
    assert_eq!(client.error().await, "invalid_request", "no settings yet");
    client.update(json!({ "transcription": {} })).await;
    let error = client.next().await;
    assert_eq!(
        error["error"]["param"],
        "session.audio.input.transcription.model"
    );
    client
        .update(json!({ "transcription": { "model": "nowhere" } }))
        .await;
    assert_eq!(client.error().await, "model_not_found");
    let mut client = client.ready(by_hand()).await;

    client
        .send(json!({ "type": "input_audio_buffer.append", "audio": "AA==", "event_id": "mine" }))
        .await;
    let error = client.next().await;
    assert_eq!(error["error"]["event_id"], "mine");
    assert_eq!(error["error"]["param"], "audio");
    client
        .send(json!({ "type": "input_audio_buffer.clear" }))
        .await;
    assert_eq!(client.error().await, "unsupported_capability");
    client.send_raw(vec![1_u8, 2].into()).await;
    assert_eq!(client.error().await, "invalid_request");
    client.audio(&vec![0; 900 * 1_024]).await;
    assert_eq!(client.error().await, "input_too_large");
    client.update(by_hand()).await;
    assert_eq!(client.next().await["type"], "session.updated", "the same");
    client.update(json!({})).await;
    assert_eq!(client.error().await, "invalid_request", "other settings");
    client.audio(b"aa").await;
    assert_eq!(client.next().await["delta"], "still");

    client.close().await;
    assert_eq!(script.sent()[0].audio, b"aa");
}

#[tokio::test]
async fn a_client_that_vanishes_is_kept_as_one_that_left() {
    let (gateway, script) = Gateway::of([vec![]], "").await;
    let mut client = gateway.client().await.ready(by_hand()).await;
    client.audio(b"aabb").await;
    script.wait_for(|sent| !sent.audio.is_empty()).await;

    drop(client);

    script.wait_for(|sent| sent.finished).await;
    let (row, _) = gateway.row().await;
    assert_eq!(row["outcome"], "client_closed");
    assert_eq!(row["service"], "first");
    assert_eq!(row["first_ms"], Value::Null);
}

/// A provider that finds no pauses still serves a client that did not ask
/// for them by name, and the session says that only the client ends phrases.
#[tokio::test]
async fn a_session_says_when_only_the_client_ends_phrases() {
    let script = Arc::new(ScriptedLive::always(Vec::new()).without_pauses());
    let gateway = Gateway::start([&script, &Arc::new(ScriptedLive::new([]))], "", "").await;
    let mut client = gateway.client().await;
    client.update(json!({})).await;
    let updated = client.next().await;
    assert_eq!(updated["type"], "session.updated", "{updated}");
    let input = &updated["session"]["audio"]["input"];
    assert_eq!(input["turn_detection"], Value::Null, "{updated}");
    client.close().await;
}
