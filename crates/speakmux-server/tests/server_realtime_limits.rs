//! Who may open a live transcription, how many at once, for how long, and
//! what a stop of the server does to one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_live;

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use server_common::{KEY, client};
use server_live::{BOUND, Client, Gateway};
use speakmux_core::testkit::{Cue, ScriptedLive};

const QUERY: &str = "?intent=transcription";

/// The status and the code of a request that is refused.
async fn refused(gateway: &Gateway, query: &str, headers: &[(&'static str, &str)]) -> (u16, Value) {
    let refusal = Client::open(&gateway.server, query, headers).await;
    let (status, body) = refusal.err().expect("it was opened");
    (status, body["error"]["code"].clone())
}

#[tokio::test]
async fn a_session_is_refused_before_it_opens() {
    let (gateway, _) = Gateway::of([], "").await;
    let own = format!("http://{}", gateway.server.addr);

    let no_key = refused(&gateway, QUERY, &[("authorization", "Bearer zq-wrong")]).await;
    assert_eq!(no_key, (401, json!("invalid_api_key")));
    let elsewhere = refused(&gateway, QUERY, &[("origin", "https://attacker.example")]).await;
    assert_eq!(elsewhere, (403, json!("forbidden_origin")));
    let no_agent = refused(&gateway, "?model=gpt-realtime", &[]).await;
    assert_eq!(no_agent, (404, json!("model_not_found")));
    let nothing = refused(&gateway, "", &[]).await;
    assert_eq!(nothing, (400, json!("invalid_request")));
    let plain = client()
        .get(gateway.server.url("/v1/realtime?intent=transcription"))
        .bearer_auth(KEY)
        .send()
        .await
        .unwrap();
    assert_eq!(plain.status(), 400);

    let own_page = Client::open(&gateway.server, QUERY, &[("origin", &own)]).await;
    assert!(own_page.is_ok(), "the gateway's own page may");
}

#[tokio::test]
async fn while_streaming_is_off_there_is_no_live_transcription() {
    let (gateway, _) = Gateway::of([], "[streaming]\nenabled = false\n").await;
    let off = refused(&gateway, QUERY, &[]).await;
    assert_eq!(off, (400, json!("invalid_request")));
}

#[tokio::test]
async fn no_more_than_max_sessions_are_open_at_once() {
    let (gateway, _) = Gateway::of([], "[streaming]\nmax_sessions = 1\n").await;
    let first = gateway.client().await;

    let second = refused(&gateway, QUERY, &[]).await;
    assert_eq!(second, (429, json!("too_many_sessions")));

    first.close().await;
    let began = Instant::now();
    while Client::open(&gateway.server, QUERY, &[]).await.is_err() {
        assert!(began.elapsed() < BOUND, "the place was not given back");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// An open session is not one of `max_connections`.
#[tokio::test]
async fn a_session_holds_no_connection_slot() {
    let script = Arc::new(ScriptedLive::new([vec![]]));
    let gateway = Gateway::start([&script, &script], "max_connections = 2\n", "").await;
    let first = gateway.client().await;
    let second = gateway.client().await;
    let third = gateway.client().await;

    let health = client().get(gateway.server.url("/health")).send();
    let health = tokio::time::timeout(BOUND, health).await.unwrap();

    assert_eq!(health.unwrap().status(), 200);
    for client in [first, second, third] {
        client.close().await;
    }
}

/// The last words come before the error that says why it is over.
#[tokio::test]
async fn a_session_ends_at_its_longest_time_and_without_audio() {
    for (limit, text) in [
        ("max_session_seconds = 1", "max_session_seconds"),
        ("client_idle_seconds = 1", "client_idle_seconds"),
    ] {
        let script = Arc::new(ScriptedLive::new([vec![Cue::Heard(2), Cue::settled("he")]]));
        let extra = format!("[streaming]\n{limit}\n");
        let gateway = Gateway::start([&script, &script], "", &extra).await;
        let mut client = gateway.client().await.ready(json!({})).await;
        client.audio(b"aa").await;
        assert_eq!(client.next().await["delta"], "he");

        let error = client.next().await;

        assert_eq!(error["error"]["code"], "session_expired");
        let message = error["error"]["message"].as_str().unwrap();
        assert!(message.contains(text), "{message}");
        assert_eq!(client.closed().await, 1000);
        assert!(script.sent()[0].finished);
        assert_eq!(gateway.row().await.0["outcome"], "ok");
    }
}

/// Told to stop, the server lets a session say its last words and closes it.
#[tokio::test]
async fn a_stop_ends_a_session_after_its_last_words() {
    let script = Arc::new(ScriptedLive::new([vec![
        Cue::Heard(2),
        Cue::settled("he"),
        Cue::wait(300),
        Cue::phrase("hello"),
    ]]));
    let mut gateway = Gateway::start([&script, &script], "shutdown_grace_ms = 5000\n", "").await;
    let mut client = gateway.client().await.ready(json!({})).await;
    client.audio(b"aa").await;
    assert_eq!(client.next().await["delta"], "he");

    gateway.server.shut_down();

    assert_eq!(client.next().await["type"], "input_audio_buffer.committed");
    assert_eq!(client.next().await["transcript"], "hello");
    assert_eq!(client.closed().await, 1001);
    let stopped = tokio::time::timeout(BOUND, gateway.server.stop()).await;
    stopped.unwrap().unwrap();
}

/// A provider that never ends does not hold up the stop past the grace.
#[tokio::test]
async fn a_stop_cuts_a_session_off_when_the_grace_is_over() {
    let script = Arc::new(ScriptedLive::new([vec![Cue::Commits(1)]]));
    let mut gateway = Gateway::start([&script, &script], "shutdown_grace_ms = 300\n", "").await;
    let _client = gateway.client().await.ready(json!({})).await;

    let began = Instant::now();
    gateway.server.shut_down();
    let stopped = tokio::time::timeout(BOUND, gateway.server.stop()).await;

    stopped.unwrap().unwrap();
    assert!(began.elapsed() < Duration::from_secs(3));
}
