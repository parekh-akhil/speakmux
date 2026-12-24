//! Live sessions against a local WebSocket server that plays Google's side,
//! with messages written from its pages.

use std::time::Duration;

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    ErrorKind, LiveRequest, LiveSession, ProviderError, SttProvider, Turns,
};
use speakmux_core::testkit::{Act, SocketServer, test_context};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::CREDENTIAL;
use crate::gemini::provider_at;
use crate::session::tests::said;

fn request() -> LiveRequest {
    LiveRequest {
        model: "gemini-transcribe-live-1".to_owned(),
        language: Some("hi-IN".to_owned()),
        prompt: Some("Priya, Bhaskar".to_owned()),
        sample_rate: 24_000,
        turns: Turns::Detected {
            silence_ms: Some(700),
            optional: false,
        },
    }
}

/// A session in which only the client ends phrases.
fn by_hand() -> LiveRequest {
    LiveRequest {
        turns: Turns::Committed,
        ..request()
    }
}

async fn open(server: &SocketServer, request: LiveRequest) -> Result<LiveSession, ProviderError> {
    provider_at(server.url(), test_context())
        .live(request)
        .await
}

/// Google sends its JSON as binary messages.
fn set_up() -> Act {
    Act::SayBinary(json!({ "setupComplete": {} }).to_string())
}

fn content(content: &Value) -> Act {
    Act::SayBinary(json!({ "serverContent": content }).to_string())
}

fn interim(text: &str) -> Act {
    content(&json!({ "interimInputTranscription": { "text": text } }))
}

fn settled(text: &str) -> Act {
    content(&json!({ "inputTranscription": { "text": text, "languageCode": "hi-IN" } }))
}

fn sent(server: &SocketServer) -> Vec<Value> {
    let texts = server.seen().texts;
    let read = |text: &String| serde_json::from_str(text).unwrap();
    texts.iter().map(read).collect()
}

#[tokio::test]
async fn the_first_message_holds_the_settings_and_a_header_the_key() {
    let server = SocketServer::play(&[], vec![Act::Told("setup"), set_up()]).await;

    let session = open(&server, request()).await.unwrap();

    assert_eq!(session.sample_rate, 16_000);
    assert!(session.events.heard_from().is_some());
    let seen = server.seen();
    assert_eq!(
        seen.target,
        "/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent"
    );
    assert_eq!(seen.header("x-goog-api-key"), Some(CREDENTIAL));
    assert_eq!(
        sent(&server),
        [json!({ "setup": {
            "model": "models/gemini-transcribe-live-1",
            "generationConfig": { "responseModalities": ["TEXT"] },
            "inputAudioTranscription": {
                "languageCodes": ["hi-IN"],
                "customVocabulary": ["Priya", "Bhaskar"],
            },
            "realtimeInputConfig": {
                "automaticActivityDetection": { "silenceDurationMs": 700 },
            },
        }})]
    );
}

#[tokio::test]
async fn words_come_early_then_settled() {
    let server = SocketServer::play(
        &[],
        vec![
            set_up(),
            Act::Told("audio/pcm"),
            interim("na"),
            interim("namaste"),
            settled("Namaste."),
            content(&json!({ "turnComplete": true })),
            interim("kaise"),
            settled("Kaise ho?"),
            Act::Told("audioStreamEnd"),
        ],
    )
    .await;
    let LiveSession {
        mut input,
        mut events,
        ..
    } = open(&server, request()).await.unwrap();

    let speak = async {
        input.audio(Bytes::from(vec![0; 40_000])).await.unwrap();
        tokio::time::sleep(Duration::from_millis(600)).await;
        input.finish().await.unwrap();
    };
    let ((), (texts, error)) = tokio::join!(speak, said(&mut events));
    assert_eq!(error, None);
    assert_eq!(
        texts,
        [
            "na",
            "namaste",
            "Namaste.",
            ".Namaste.",
            "kaise",
            "Kaise ho?",
            ".Kaise ho?"
        ]
    );
    let sent = sent(&server);
    let audio = |message: &Value| message["realtimeInput"]["audio"].clone();
    assert_eq!(audio(&sent[1])["mimeType"], "audio/pcm;rate=16000");
    let length = |message: &Value| audio(message)["data"].as_str().unwrap().len();
    assert_eq!((length(&sent[1]), length(&sent[2])), (42_668, 10_668));
    assert_eq!(
        sent[3],
        json!({ "realtimeInput": { "audioStreamEnd": true } })
    );
}

/// The client says where its speech begins and ends, and every utterance in
/// between is part of the phrase.
#[tokio::test]
async fn a_client_can_end_phrases_itself() {
    let server = SocketServer::play(
        &[],
        vec![
            set_up(),
            Act::Told("audio/pcm"),
            settled("One."),
            Act::Told("activityEnd"),
            interim("tw"),
            settled("Two."),
        ],
    )
    .await;
    let telephone = LiveRequest {
        sample_rate: 8_000,
        ..by_hand()
    };
    let LiveSession {
        sample_rate,
        mut input,
        mut events,
        ..
    } = open(&server, telephone).await.unwrap();
    assert_eq!(sample_rate, 8_000);

    let speak = async {
        input.audio(Bytes::from_static(b"aaaa")).await.unwrap();
        input.audio(Bytes::from_static(b"bbbb")).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        input.commit().await.unwrap();
        input.finish().await.unwrap();
    };
    let ((), (texts, error)) = tokio::join!(speak, said(&mut events));
    assert_eq!(error, None);
    assert_eq!(texts, ["One.", "One. tw", " Two.", "!One. Two."]);
    let inputs: Vec<String> = sent(&server)
        .iter()
        .skip(1)
        .map(|message| {
            message["realtimeInput"]
                .as_object()
                .unwrap()
                .keys()
                .next()
                .unwrap()
                .clone()
        })
        .collect();
    assert_eq!(inputs, ["activityStart", "audio", "audio", "activityEnd"]);
    let setup = &sent(&server)[0]["setup"]["realtimeInputConfig"];
    assert_eq!(
        setup["automaticActivityDetection"],
        json!({ "disabled": true })
    );
}

/// Google may say nothing of audio that ends in silence.
#[tokio::test]
async fn an_end_without_an_answer_does_not_wait_for_ever() {
    let server = SocketServer::play(&[], vec![set_up()]).await;
    let mut session = open(&server, by_hand()).await.unwrap();

    session
        .input
        .audio(Bytes::from_static(b"aa"))
        .await
        .unwrap();
    session.input.commit().await.unwrap();
    session.input.finish().await.unwrap();

    assert_eq!(
        said(&mut session.events).await,
        (vec!["!".to_owned()], None)
    );
}

#[tokio::test]
async fn a_session_that_does_not_open_is_an_error_of_its_reason() {
    for (act, kind) in [
        (
            Act::CloseFor(1007, "API key not valid. Please pass a valid API key."),
            ErrorKind::Auth,
        ),
        (
            Act::CloseFor(1011, "You exceeded your current quota"),
            ErrorKind::Quota,
        ),
        (
            Act::CloseFor(1007, "Request contains an invalid argument."),
            ErrorKind::InvalidRequest,
        ),
        (
            Act::CloseFor(1008, "models/zq is not found"),
            ErrorKind::InvalidRequest,
        ),
        (Act::CloseFor(1011, "Internal error"), ErrorKind::Upstream),
        (Act::Drop, ErrorKind::Transport),
        (Act::Say("zq".to_owned()), ErrorKind::InvalidResponse),
    ] {
        let server = SocketServer::play(&[], vec![Act::Told("setup"), act.clone()]).await;
        let error = open(&server, request()).await.unwrap_err();
        assert_eq!(error.kind(), kind, "{act:?}");
    }
}

/// Google refuses a request for a session with a status, as any other.
#[tokio::test]
async fn a_refusal_is_an_error_of_its_status() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1beta", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = stream.read(&mut [0; 4_096]).await.unwrap();
        let body = r#"{"error":{"code":403,"message":"no","status":"PERMISSION_DENIED"}}"#;
        let head = "HTTP/1.1 403 Forbidden\r\ncontent-type: application/json";
        let answer = format!("{head}\r\ncontent-length: {}\r\n\r\n{body}", body.len());
        stream.write_all(answer.as_bytes()).await.unwrap();
    });

    let gemini = provider_at(url.parse().unwrap(), test_context());
    let error = gemini.live(request()).await.unwrap_err();

    assert_eq!((error.kind(), error.status()), (ErrorKind::Auth, Some(403)));
}

#[tokio::test]
async fn a_session_that_breaks_is_an_error() {
    for (act, kind) in [
        (Act::Close(1011), ErrorKind::Upstream),
        (Act::Drop, ErrorKind::Transport),
        (Act::Say("zq".to_owned()), ErrorKind::InvalidResponse),
    ] {
        let acts = vec![
            set_up(),
            settled("One."),
            content(&json!({ "generationComplete": true })),
            Act::Say(json!({ "goAway": { "timeLeft": "10s" } }).to_string()),
            act,
        ];
        let server = SocketServer::play(&[], acts).await;
        let mut session = open(&server, request()).await.unwrap();

        let (texts, error) = said(&mut session.events).await;

        assert_eq!(texts, ["One.", ".One."]);
        assert_eq!(error, Some(kind));
    }
}
