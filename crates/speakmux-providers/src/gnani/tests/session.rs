//! Live sessions against a local WebSocket server that plays Gnani's side,
//! with messages written from its pages.

use std::time::Duration;

use bytes::Bytes;
use serde_json::json;
use speakmux_core::speech::{
    ErrorKind, LiveEvent, LiveRequest, LiveSession, ProviderError, SttProvider, Turns,
};
use speakmux_core::testkit::{Act, SocketServer, replay, test_context};

use super::{json_answer, provider};
use crate::gnani::provider_at;
use crate::session::tests::said;

fn request() -> LiveRequest {
    LiveRequest {
        model: "prisma-v3.0".to_owned(),
        language: Some("hi".to_owned()),
        prompt: None,
        sample_rate: 24_000,
        turns: Turns::Detected {
            silence_ms: Some(500),
            optional: false,
        },
    }
}

async fn open(server: &SocketServer, request: LiveRequest) -> Result<LiveSession, ProviderError> {
    provider_at(server.url(), test_context())
        .live(request)
        .await
}

fn connected() -> Act {
    Act::Say(json!({ "type": "connected", "message": "ready", "request_id": "r-1" }).to_string())
}

fn says(kind: &str) -> Act {
    Act::Say(json!({ "type": kind, "timestamp": "2026-12-24T12:00:00Z" }).to_string())
}

fn transcript(text: &str) -> Act {
    let mut message = json!({ "type": "transcript", "text": text, "is_final": true });
    if !text.is_empty() {
        message["detected_language_code"] = json!("gu-IN");
    }
    Act::Say(message.to_string())
}

fn silence(pieces: usize) -> Bytes {
    Bytes::from(vec![0; pieces * 1_024])
}

#[tokio::test]
async fn a_session_is_asked_for_in_headers() {
    let server = SocketServer::play(&[], vec![connected()]).await;
    let request = LiveRequest {
        prompt: Some("Bhaskar, अहमदाबाद".to_owned()),
        ..request()
    };

    let session = open(&server, request).await.unwrap();

    assert_eq!(session.sample_rate, 16_000);
    assert_eq!(session.events.provider_requests(), ["r-1"]);
    let seen = server.seen();
    assert_eq!(seen.target, "/v1/stt/v3/stream");
    for (name, value) in [
        ("x-api-key-id", "speakmux-test-credential"),
        ("language_code", "hi-IN"),
        ("model", "prisma-v3.0"),
        ("format", "transcribe"),
        ("x-sample-rate", "16000"),
        ("x-min-silence-ms", "500"),
        ("x-idle-timeout-sec", "900"),
        (
            "keyterms",
            r#"["Bhaskar","\u0905\u0939\u092e\u0926\u093e\u092c\u093e\u0926"]"#,
        ),
    ] {
        assert_eq!(seen.header(name), Some(value), "{name}");
    }
}

#[tokio::test]
async fn without_a_language_the_newer_model_finds_it_and_the_older_is_refused() {
    let server = SocketServer::play(&[], vec![connected()]).await;
    let telephone = LiveRequest {
        language: None,
        sample_rate: 8_000,
        turns: Turns::Detected {
            silence_ms: Some(9_000),
            optional: false,
        },
        ..request()
    };
    let session = open(&server, telephone.clone()).await.unwrap();
    assert_eq!(session.sample_rate, 8_000);
    let seen = server.seen();
    assert_eq!(seen.header("language_code"), Some("indic-auto"));
    assert_eq!(seen.header("x-min-silence-ms"), Some("2000"));

    let older = LiveRequest {
        model: "prisma-v2.5".to_owned(),
        ..telephone
    };
    let error = open(&server, older).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
}

/// The audio goes in messages of 1,024 bytes, the last filled with silence,
/// and an utterance is a phrase, whoever ended it.
#[tokio::test]
async fn utterances_are_phrases() {
    let server = SocketServer::play(
        &[],
        vec![
            connected(),
            Act::Heard(1_024),
            says("speech_start"),
            says("processing"),
            transcript("પહેલું"),
            Act::Heard(4_096),
            says("speech_start"),
            Act::Told("commit"),
            says("processing"),
            transcript("બીજું"),
        ],
    )
    .await;
    let LiveSession {
        mut input,
        mut events,
        ..
    } = open(&server, request()).await.unwrap();

    input.audio(silence(1)).await.unwrap();
    for expected in ["start", "settled", "phrase"] {
        let event = events.next().await.unwrap().unwrap();
        let kind = match event {
            LiveEvent::SpeechStarted { .. } => "start",
            LiveEvent::Settled { .. } => "settled",
            LiveEvent::Phrase(phrase) => {
                assert_eq!(phrase.language.as_deref(), Some("gu-IN"));
                assert!(!phrase.committed);
                "phrase"
            }
            LiveEvent::Partial { .. } => "partial",
        };
        assert_eq!(kind, expected);
    }
    input.audio(Bytes::from(vec![7; 2_500])).await.unwrap();
    input.commit().await.unwrap();
    input.finish().await.unwrap();

    let (texts, error) = said(&mut events).await;
    assert_eq!(error, None);
    assert_eq!(texts, ["બીજું", "!બીજું"]);
    let seen = server.seen();
    assert_eq!(seen.pieces, [1_024; 4]);
    assert_eq!(&seen.audio[1_024..3_524], [7; 2_500]);
    assert_eq!(&seen.audio[3_524..], [0; 572]);
    assert_eq!(seen.texts, [r#"{"type":"commit"}"#], "one is enough");
}

/// When only the client ends phrases, what Gnani ends are parts of one.
#[tokio::test]
async fn a_phrase_the_client_ends_holds_every_utterance() {
    let server = SocketServer::play(
        &[],
        vec![
            connected(),
            Act::Heard(1_024),
            says("speech_start"),
            transcript("one"),
            says("speech_start"),
            Act::Told("commit"),
            transcript("two"),
        ],
    )
    .await;
    let request = LiveRequest {
        turns: Turns::Committed,
        ..request()
    };
    let LiveSession {
        mut input,
        mut events,
        ..
    } = open(&server, request).await.unwrap();
    assert_eq!(server.seen().header("x-min-silence-ms"), None);

    let speak = async {
        input.audio(silence(1)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        input.commit().await.unwrap();
        input.finish().await.unwrap();
    };
    let ((), (texts, error)) = tokio::join!(speak, said(&mut events));
    assert_eq!(error, None);
    assert_eq!(texts, ["one", " two", "!one two"]);
}

/// Nothing is said of audio without speech, so the end of a phrase is
/// answered after a while, and the session ends.
#[tokio::test]
async fn silence_ends_with_an_empty_phrase() {
    let server = SocketServer::play(&[], vec![connected()]).await;
    let mut session = open(&server, request()).await.unwrap();

    session.input.audio(silence(2)).await.unwrap();
    session.input.commit().await.unwrap();
    session.input.audio(silence(1)).await.unwrap();
    session.input.finish().await.unwrap();

    let (texts, error) = said(&mut session.events).await;
    assert_eq!(error, None);
    assert_eq!(texts, ["!"]);
}

/// A file sent at once goes at about the speed of speech.
#[tokio::test]
async fn audio_that_comes_at_once_is_slowed_down() {
    let server = SocketServer::play(&[], vec![connected()]).await;
    let mut session = open(&server, request()).await.unwrap();
    let began = tokio::time::Instant::now();

    // A second and a quarter: a second at the pace, less what may go ahead.
    session.input.audio(silence(39)).await.unwrap();

    let took = began.elapsed();
    assert!(took >= Duration::from_millis(700), "{took:?}");
    assert!(took <= Duration::from_millis(2_000), "{took:?}");
}

#[tokio::test]
async fn a_session_that_does_not_open_is_an_error() {
    let refusal = || Act::Say(json!({ "type": "error", "message": "bad header" }).to_string());
    for (acts, kind, message) in [
        (
            vec![refusal(), Act::Close(1008)],
            ErrorKind::InvalidRequest,
            "bad header",
        ),
        (
            vec![refusal(), Act::Close(1011)],
            ErrorKind::Upstream,
            "bad header",
        ),
        (vec![Act::Close(1008)], ErrorKind::InvalidRequest, "closed"),
        (vec![Act::Drop], ErrorKind::Transport, "lost"),
        (
            vec![Act::Say("zq".to_owned())],
            ErrorKind::InvalidResponse,
            "cannot be read",
        ),
    ] {
        let server = SocketServer::play(&[], acts.clone()).await;
        let error = open(&server, request()).await.unwrap_err();
        assert_eq!(error.kind(), kind, "{acts:?}");
        assert!(error.to_string().contains(message), "{error}");
    }

    let body = json!({ "detail": { "error_code": "INVALID_API_KEY", "message": "no" } });
    let server = replay(&json_answer(401, &body)).await;
    let error = provider(&server).live(request()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Auth);
}

#[tokio::test]
async fn a_session_that_breaks_is_an_error() {
    for (act, kind) in [
        (says("error"), ErrorKind::Upstream),
        (Act::Close(1001), ErrorKind::Upstream),
        (Act::Drop, ErrorKind::Transport),
    ] {
        let acts = vec![connected(), says("speech_start"), transcript("one"), act];
        let server = SocketServer::play(&[], acts).await;
        let mut session = open(&server, request()).await.unwrap();

        let (texts, error) = said(&mut session.events).await;

        assert_eq!(texts, ["one", ".one"]);
        assert_eq!(error, Some(kind));
        assert!(session.events.next().await.unwrap().is_none());
    }
}

/// Gnani has live sessions, and gives words only once an utterance is over.
#[tokio::test]
async fn unsupported_stt_live_partials() {
    let acts = vec![
        connected(),
        says("speech_start"),
        says("processing"),
        Act::Told("commit"),
        transcript("one two"),
    ];
    let server = SocketServer::play(&[], acts).await;
    let mut session = open(&server, request()).await.unwrap();
    session.input.audio(silence(2)).await.unwrap();
    session.input.commit().await.unwrap();
    session.input.finish().await.unwrap();

    while let Some(event) = session.events.next().await.unwrap() {
        assert!(!matches!(event, LiveEvent::Partial { .. }));
    }
}
