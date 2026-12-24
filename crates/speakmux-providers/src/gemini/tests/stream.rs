//! Speech passed on while Gemini makes it: the request, the events, the
//! tokens of the last one, and the ends that are errors.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, SpeechStream, TtsField, TtsProvider, TtsRequest,
};
use speakmux_core::testkit::{Recording, replay, silent};

use super::{answer, json_answer, provider, tts_request};

/// An answer of the events `data`, each named by its `event_type`, and the
/// event `done`, as Google's streaming guide shows them.
fn events(data: &[Value]) -> Recording {
    let mut body: String = data
        .iter()
        .map(|data| {
            let name = data["event_type"].as_str().unwrap();
            format!("event: {name}\ndata: {data}\n\n")
        })
        .collect();
    body.push_str("event: done\ndata: [DONE]\n\n");
    answer(
        200,
        &[("content-type", "text/event-stream")],
        body.as_bytes(),
    )
}

fn created() -> Value {
    json!({ "event_type": "interaction.created",
            "interaction": { "id": "interactions/0", "status": "in_progress" } })
}

fn step(kind: &str) -> Value {
    json!({ "event_type": format!("step.{kind}"), "index": 0, "step": { "type": "model_output" } })
}

fn delta(audio: &[u8]) -> Value {
    json!({ "event_type": "step.delta", "index": 0, "delta": {
        "type": "audio", "mime_type": "audio/l16", "data": STANDARD.encode(audio),
        "sample_rate": 24_000, "channels": 1 } })
}

fn completed(status: &str) -> Value {
    json!({ "event_type": "interaction.completed", "interaction": {
        "id": "interactions/0", "status": status,
        "usage": { "total_input_tokens": 5, "total_output_tokens": 40, "total_tokens": 45 } } })
}

/// The audio of `speech`, or the error it ends with.
async fn all(speech: &mut SpeechStream) -> Result<Vec<u8>, ProviderError> {
    let mut audio = Vec::new();
    while let Some(piece) = speech.audio.next().await? {
        audio.extend_from_slice(&piece);
    }
    Ok(audio)
}

#[tokio::test]
async fn the_deltas_are_given_in_order_as_a_wav_file_with_the_tokens_at_the_end() {
    let unknown = json!({ "event_type": "step.thinking", "delta": "something new" });
    let text = json!({ "event_type": "step.delta", "delta": { "type": "text", "text": "hm" } });
    let other = json!({ "event_type": "step.delta", "delta": { "type": "sign", "data": [1] } });
    let sent = [
        created(),
        step("start"),
        text,
        delta(b"aabb"),
        delta(b"ccdd"),
        step("stop"),
        completed("completed"),
    ];
    let server = replay(&events(&sent)).await;
    let request = TtsRequest {
        language: Some("en".into()),
        ..tts_request()
    };

    let mut speech = provider(&server).stream(request.clone()).await.unwrap();

    assert!(speech.as_made);
    assert_eq!(speech.format, AudioFormat::Wav);
    assert_eq!(speech.ignored, [TtsField::Language]);
    let audio = all(&mut speech).await.unwrap();
    assert!(audio.starts_with(b"RIFF"));
    assert!(audio.ends_with(b"aabbccdd"));
    assert_eq!(audio.len(), 44 + 8);
    let tokens = speech.audio.tokens().unwrap();
    assert_eq!((tokens.text_in, tokens.audio_out), (5, 40));

    let seen = server.last_request().unwrap();
    assert!(seen.path.ends_with("/interactions"), "{}", seen.path);
    let mut streamed: Value = serde_json::from_slice(&seen.body).unwrap();
    assert_eq!(streamed["stream"], true);
    assert_eq!(
        streamed["response_format"],
        json!({ "type": "audio", "mime_type": "audio/l16", "sample_rate": 24_000 })
    );

    // But for these two fields the body is that of a whole answer.
    let _ = provider(&server).synthesize(request).await;
    let mut whole: Value = serde_json::from_slice(&server.last_request().unwrap().body).unwrap();
    assert_eq!(whole.get("stream"), None);
    whole["stream"] = json!(true);
    whole["response_format"] = Value::Null;
    streamed["response_format"] = Value::Null;
    assert_eq!(streamed, whole);

    let server = replay(&events(&[
        unknown,
        other,
        delta(b"aabb"),
        completed("completed"),
    ]))
    .await;
    let mut speech = provider(&server).stream(tts_request()).await.unwrap();
    assert_eq!(all(&mut speech).await.unwrap().len(), 44 + 4);
}

/// The error of an answer of `sent` to a request for PCM.
async fn error_of(sent: &[Value]) -> ProviderError {
    let server = replay(&events(sent)).await;
    let request = TtsRequest {
        format: AudioFormat::Pcm16 {
            sample_rate: 24_000,
        },
        ..tts_request()
    };
    let mut speech = provider(&server).stream(request).await.unwrap();
    all(&mut speech).await.unwrap_err()
}

fn plain_delta(data: &Value) -> Value {
    json!({ "event_type": "step.delta", "delta": { "type": "audio", "data": data } })
}

#[tokio::test]
async fn speech_that_did_not_complete_or_cannot_be_read_is_an_error() {
    let sound = plain_delta(&json!("AAAA"));
    let mut slower = delta(b"aabb");
    slower["delta"]["sample_rate"] = json!(16_000);
    let cases = [
        (vec![created(), sound.clone()], ErrorKind::Transport),
        (
            vec![sound.clone(), completed("incomplete")],
            ErrorKind::Upstream,
        ),
        (vec![completed("completed")], ErrorKind::InvalidResponse),
        (
            vec![plain_delta(&json!("not base64!"))],
            ErrorKind::InvalidResponse,
        ),
        (vec![plain_delta(&json!(7))], ErrorKind::InvalidResponse),
        // 16000 Hz, where 24000 were asked for.
        (vec![slower], ErrorKind::InvalidResponse),
    ];
    for (sent, kind) in cases {
        assert_eq!(error_of(&sent).await.kind(), kind, "{sent:?}");
    }
}

#[tokio::test]
async fn an_error_event_gives_its_kind_and_message_without_the_key() {
    let key = "speakmux-test-credential";
    let cases = [
        ("gateway_timeout", ErrorKind::Upstream),
        ("rate_limit_exceeded", ErrorKind::Quota),
        (
            "https://ai.google.dev/errors/quota_exceeded",
            ErrorKind::Quota,
        ),
        ("permission_denied", ErrorKind::Auth),
        ("invalid_request", ErrorKind::InvalidRequest),
    ];
    for (code, kind) in cases {
        let event = json!({ "event_type": "error",
                            "error": { "code": code, "message": format!("no, {key}") } });
        let error = error_of(&[created(), event]).await;
        assert_eq!(error.kind(), kind, "{code}");
        assert_eq!(error.message(), "no, [redacted]");
    }
    let bare = error_of(&[json!({ "event_type": "error" })]).await;
    assert_eq!(bare.kind(), ErrorKind::Upstream);
}

#[tokio::test]
async fn an_error_answer_and_json_are_errors_before_any_audio() {
    let limited = json!({ "error": { "code": "rate_limit_exceeded", "message": "m" } });
    for (status, body, kind) in [
        (429, limited, ErrorKind::Quota),
        (
            200,
            json!({ "status": "completed" }),
            ErrorKind::InvalidResponse,
        ),
    ] {
        let server = replay(&json_answer(status, &body)).await;
        let error = provider(&server).stream(tts_request()).await.unwrap_err();
        assert_eq!(error.kind(), kind);
    }
}

#[tokio::test]
async fn what_a_whole_answer_refuses_is_refused_before_sending() {
    let server = silent().await;
    let refused = [
        TtsRequest {
            format: AudioFormat::Mp3,
            ..tts_request()
        },
        TtsRequest {
            speed: Some(1.2),
            ..tts_request()
        },
    ];
    for request in refused {
        let error = provider(&server).stream(request).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
    }
    // Google refuses to stream at another rate than its own.
    let slower = TtsRequest {
        format: AudioFormat::Pcm16 {
            sample_rate: 16_000,
        },
        ..tts_request()
    };
    let error = provider(&server).stream(slower).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);
    assert!(server.last_request().is_none());
}
