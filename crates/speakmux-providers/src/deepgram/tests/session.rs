//! Live sessions against a local WebSocket server that plays Deepgram's
//! side.

use std::time::Duration;

use bytes::Bytes;
use serde_json::json;
use speakmux_core::speech::{
    ErrorKind, LiveEvent, LiveEvents, LiveRequest, LiveSession, ProviderError, SttProvider, Turns,
};
use speakmux_core::testkit::{Act, SocketServer, replay, test_context};

use super::{CREDENTIAL, json_answer, provider};
use crate::deepgram::provider_at;

const ID: &str = "00000000-0000-0000-0000-000000000000";

fn request() -> LiveRequest {
    LiveRequest {
        model: "nova-3".to_owned(),
        language: Some("en".to_owned()),
        prompt: Some("Priya Deshmukh, Ahmedabad".to_owned()),
        sample_rate: 24_000,
        turns: Turns::Detected {
            silence_ms: Some(500),
        },
    }
}

async fn open(server: &SocketServer, request: LiveRequest) -> Result<LiveSession, ProviderError> {
    provider_at(server.url(), test_context())
        .live(request)
        .await
}

/// A message about the stretch from `start` to `end`, with `fields` true.
fn results(text: &str, start: f64, end: f64, fields: &[&str]) -> Act {
    let mut message = json!({
        "type": "Results", "start": start, "duration": end - start,
        "channel": { "alternatives": [{ "transcript": text, "words": [] }] },
    });
    for field in fields {
        message[*field] = json!(true);
    }
    Act::Say(message.to_string())
}

/// Every text until the end: `!` before a phrase the client ended, `.`
/// before another, and the kind of the error that broke the session.
async fn said(events: &mut Box<dyn LiveEvents>) -> (Vec<String>, Option<ErrorKind>) {
    let mut said = Vec::new();
    loop {
        let next = tokio::time::timeout(Duration::from_secs(5), events.next()).await;
        match next.expect("the session says nothing") {
            Ok(Some(LiveEvent::Phrase(phrase))) if phrase.committed => {
                said.push(format!("!{}", phrase.text));
            }
            Ok(Some(LiveEvent::Phrase(phrase))) => said.push(format!(".{}", phrase.text)),
            Ok(Some(LiveEvent::Partial { text } | LiveEvent::Settled { text })) => said.push(text),
            Ok(Some(LiveEvent::SpeechStarted { .. })) => {}
            Ok(None) => return (said, None),
            Err(error) => return (said, Some(error.kind())),
        }
    }
}

#[tokio::test]
async fn a_session_is_asked_for_in_the_query_with_the_key_in_a_header() {
    let server = SocketServer::play(&[("dg-request-id", ID)], vec![]).await;

    let session = open(&server, request()).await.unwrap();

    assert_eq!(session.sample_rate, 24_000);
    assert_eq!(session.events.provider_requests(), [ID]);
    let seen = server.seen();
    assert_eq!(
        seen.target,
        "/v1/listen?model=nova-3&language=en&encoding=linear16&sample_rate=24000&channels=1\
         &smart_format=true&interim_results=true&vad_events=true&endpointing=500\
         &utterance_end_ms=1000&keyterm=Priya+Deshmukh&keyterm=Ahmedabad"
    );
    let key = format!("Token {CREDENTIAL}");
    assert_eq!(seen.header("authorization"), Some(key.as_str()));
}

#[tokio::test]
async fn without_a_language_it_asks_for_many_and_a_client_that_ends_phrases_for_no_pauses() {
    let server = SocketServer::play(&[], vec![]).await;
    let request = LiveRequest {
        language: None,
        prompt: None,
        turns: Turns::Committed,
        ..request()
    };

    open(&server, request).await.unwrap();

    let target = server.seen().target;
    assert!(target.contains("&language=multi&"), "{target}");
    assert!(target.ends_with("&endpointing=false"), "{target}");
}

#[tokio::test]
async fn audio_goes_in_and_words_come_out_until_the_end() {
    let server = SocketServer::play(
        &[],
        vec![
            Act::Heard(48_000),
            results("hello", 0.0, 0.8, &[]),
            results("Hello", 0.0, 1.0, &["is_final"]),
            Act::Told("Finalize"),
            results("there.", 1.0, 1.0, &["is_final", "from_finalize"]),
            Act::Told("KeepAlive"),
            Act::Told("CloseStream"),
            results("Bye.", 1.0, 1.5, &["is_final"]),
            Act::Say(json!({ "type": "Metadata", "request_id": ID }).to_string()),
            Act::Close(1000),
        ],
    )
    .await;
    let LiveSession {
        mut input,
        mut events,
        ..
    } = open(&server, request()).await.unwrap();

    input.audio(Bytes::from(vec![7; 48_000])).await.unwrap();
    input.commit().await.unwrap();
    input.keep_open().await.unwrap();
    input.finish().await.unwrap();

    let (texts, error) = said(&mut events).await;
    assert_eq!(error, None);
    assert_eq!(
        texts,
        [
            "hello",
            "Hello",
            " there.",
            "!Hello there.",
            "Bye.",
            ".Bye."
        ]
    );
    assert!(events.next().await.unwrap().is_none());
    let seen = server.seen();
    assert_eq!(seen.audio, vec![7; 48_000]);
    assert_eq!(
        seen.texts,
        [
            r#"{"type":"Finalize"}"#,
            r#"{"type":"KeepAlive"}"#,
            r#"{"type":"CloseStream"}"#,
        ]
    );
}

/// `Finalize` is not always answered; the phrase ends after a while.
#[tokio::test]
async fn an_unanswered_end_of_a_phrase_does_not_wait_for_ever() {
    let server = SocketServer::play(&[], vec![]).await;
    let mut session = open(&server, request()).await.unwrap();

    session
        .input
        .audio(Bytes::from_static(b"aa"))
        .await
        .unwrap();
    session.input.commit().await.unwrap();

    let next = tokio::time::timeout(Duration::from_secs(5), session.events.next());
    let Some(LiveEvent::Phrase(phrase)) = next.await.unwrap().unwrap() else {
        panic!("no phrase");
    };
    assert!(phrase.committed && phrase.text.is_empty());
}

#[tokio::test]
async fn a_session_that_ends_unasked_is_an_error() {
    for (act, kind) in [
        (Act::Close(1011), ErrorKind::Upstream),
        (Act::Drop, ErrorKind::Transport),
        (
            Act::Say(json!({ "type": "Error", "description": "zq" }).to_string()),
            ErrorKind::Upstream,
        ),
    ] {
        let acts = vec![results("Hello", 0.0, 1.0, &["is_final"]), act.clone()];
        let server = SocketServer::play(&[], acts).await;
        let mut session = open(&server, request()).await.unwrap();

        let (texts, error) = said(&mut session.events).await;

        assert_eq!(texts, ["Hello"]);
        assert_eq!(error, Some(kind), "{act:?}");
        assert!(session.events.next().await.unwrap().is_none());
    }
}

/// Deepgram refuses a session with a status, as it does a clip.
#[tokio::test]
async fn a_refusal_is_an_error_of_its_status() {
    let body = json!({ "err_code": "INVALID_AUTH", "err_msg": "Invalid credentials." });
    for (status, kind) in [
        (401, ErrorKind::Auth),
        (429, ErrorKind::Quota),
        (400, ErrorKind::InvalidRequest),
    ] {
        let server = replay(&json_answer(status, &body)).await;
        let error = provider(&server).live(request()).await.unwrap_err();
        assert_eq!(error.kind(), kind);
        assert_eq!(error.status(), Some(status));
    }
}

/// An answer that does not become a WebSocket is not taken for one.
#[tokio::test]
async fn an_answer_that_opens_no_session_is_an_invalid_response() {
    let server = replay(&json_answer(200, &json!({}))).await;
    let error = provider(&server).live(request()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
}
