//! Live sessions against a local WebSocket server that plays OpenAI's side,
//! with messages written from its reference.

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    ErrorKind, LiveRequest, LiveSession, ProviderError, SttProvider, Turns,
};
use speakmux_core::testkit::{Act, SocketServer, checks, test_context};

use super::spoken_case;
use crate::openai::provider_at;
use crate::session::tests::said;

const PREFIX: &str = "conversation.item.input_audio_transcription.";

fn request() -> LiveRequest {
    LiveRequest {
        model: "gpt-live-transcribe".to_owned(),
        language: Some("hi".to_owned()),
        prompt: Some("Priya, Bhaskar".to_owned()),
        sample_rate: 16_000,
        turns: Turns::Committed,
    }
}

async fn open(server: &SocketServer, request: LiveRequest) -> Result<LiveSession, ProviderError> {
    provider_at(server.url(), test_context())
        .live(request)
        .await
}

fn say(message: &Value) -> Act {
    Act::Say(message.to_string())
}

/// OpenAI's greeting, and its answer to the settings.
fn opening() -> Vec<Act> {
    vec![
        say(&json!({ "type": "session.created", "session": { "type": "transcription" } })),
        Act::Told("session.update"),
        say(&json!({ "type": "session.updated", "session": { "type": "transcription" } })),
    ]
}

fn delta(id: &str, text: &str) -> Act {
    say(&json!({ "type": format!("{PREFIX}delta"), "item_id": id, "delta": text }))
}

fn completed(id: &str, text: &str) -> Act {
    say(&json!({ "type": format!("{PREFIX}completed"), "item_id": id, "transcript": text }))
}

fn sent(server: &SocketServer) -> Vec<Value> {
    let texts = server.seen().texts;
    let read = |text: &String| serde_json::from_str(text).unwrap();
    texts.iter().map(read).collect()
}

/// A session about the short clip: words, their correction, the end.
async fn transcribing() -> SocketServer {
    let mut acts = opening();
    acts.extend([
        Act::Told("input_audio_buffer.append"),
        delta("a", "What is"),
        delta("a", " the whether"),
        Act::Told("input_audio_buffer.commit"),
        completed("a", "What is the weather?"),
    ]);
    SocketServer::play(&[], acts).await
}

#[tokio::test]
async fn cap_stt_live() {
    let server = transcribing().await;
    checks::stt_live(&server.provider(provider_at), &spoken_case()).await;
}

#[tokio::test]
async fn cap_stt_live_partials() {
    let server = transcribing().await;
    checks::stt_live_partials(&server.provider(provider_at), &spoken_case()).await;
}

#[tokio::test]
async fn the_first_message_holds_the_settings_and_a_header_the_key() {
    let server = SocketServer::play(&[], opening()).await;

    let session = open(&server, request()).await.unwrap();

    assert_eq!(session.sample_rate, 24_000);
    assert!(!session.finds_pauses);
    let seen = server.seen();
    assert_eq!(seen.target, "/v1/realtime?intent=transcription");
    assert!(
        seen.header("authorization")
            .unwrap()
            .starts_with("Bearer ")
    );
    assert_eq!(
        sent(&server),
        [json!({
            "type": "session.update",
            "session": {
                "type": "transcription",
                "audio": { "input": {
                    "format": { "type": "audio/pcm", "rate": 24_000 },
                    "transcription": {
                        "model": "gpt-live-transcribe",
                        "languages": ["hi"],
                        "prompt": "Priya, Bhaskar",
                    },
                    "turn_detection": null,
                }},
            },
        })]
    );
}

#[tokio::test]
async fn phrases_end_where_the_client_says() {
    let mut acts = opening();
    acts.extend([
        Act::Told("input_audio_buffer.append"),
        delta("a", "na"),
        delta("a", "maste"),
        Act::Told("input_audio_buffer.commit"),
        completed("a", "Namaste."),
        // The settings, audio, a commit, short audio, silence and a commit.
        Act::Texts(6),
        completed("b", "Haan."),
    ]);
    let server = SocketServer::play(&[], acts).await;
    let LiveSession {
        mut input,
        mut events,
        ..
    } = open(&server, request()).await.unwrap();

    let speak = async {
        input.audio(Bytes::from(vec![1; 9_600])).await.unwrap();
        input.commit().await.unwrap();
        input.commit().await.unwrap();
        input.audio(Bytes::from(vec![1; 1_000])).await.unwrap();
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
            "!Namaste.",
            "!",
            "Haan.",
            ".Haan."
        ]
    );
    let kinds: Vec<String> = sent(&server)
        .iter()
        .map(|message| message["type"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        kinds,
        [
            "session.update",
            "input_audio_buffer.append",
            "input_audio_buffer.commit",
            "input_audio_buffer.append",
            "input_audio_buffer.append",
            "input_audio_buffer.commit",
        ]
    );
}

/// A client that says it relies on pauses is told, so that a chain moves on;
/// one that says nothing of them gets the session.
#[tokio::test]
async fn pauses_are_refused_only_when_the_client_relies_on_them() {
    let server = SocketServer::play(&[], opening()).await;
    let with = |optional| LiveRequest {
        turns: Turns::Detected {
            silence_ms: Some(500),
            optional,
        },
        ..request()
    };

    let error = open(&server, with(false)).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
    assert_eq!(server.seen().target, "", "nothing is sent");

    let session = open(&server, with(true)).await.unwrap();
    assert!(!session.finds_pauses);
}

#[tokio::test]
async fn an_error_before_the_session_is_open_is_that_of_the_opening() {
    let cases = [
        ("invalid_api_key", ErrorKind::Auth),
        ("model_not_found", ErrorKind::InvalidRequest),
        ("insufficient_quota", ErrorKind::Quota),
    ];
    for (code, kind) in cases {
        let error = json!({ "type": "invalid_request_error", "code": code, "message": "no" });
        let acts = vec![
            say(&json!({ "type": "error", "error": error })),
            Act::Close(3_000),
        ];
        let server = SocketServer::play(&[], acts).await;
        assert_eq!(open(&server, request()).await.unwrap_err().kind(), kind);
    }
    let server = SocketServer::play(&[], vec![Act::Close(1_000)]).await;
    let error = open(&server, request()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Upstream);
}

#[tokio::test]
async fn a_session_openai_ends_early_is_broken() {
    let mut acts = opening();
    acts.push(Act::Close(1_001));
    let server = SocketServer::play(&[], acts).await;
    let mut session = open(&server, request()).await.unwrap();

    let (texts, error) = said(&mut session.events).await;

    assert!(texts.is_empty());
    assert_eq!(error, Some(ErrorKind::Upstream));
}
