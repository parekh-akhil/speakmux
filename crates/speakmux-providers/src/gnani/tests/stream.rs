//! Speech passed on while Gnani makes it: the request, the events, and how
//! each of their ends is read.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, SpeechStream, TtsField, TtsProvider, TtsRequest,
};
use speakmux_core::testkit::{Recording, replay};

use super::{answer, json_answer, provider, tts_request};

/// An answer of the events `(name, data)`, as Gnani's page shows them.
fn events(events: &[(&str, Value)]) -> Recording {
    let body: String = events
        .iter()
        .map(|(name, data)| format!("event: {name}\ndata: {data}\n\n"))
        .collect();
    answer(
        200,
        &[("content-type", "text/event-stream; charset=utf-8")],
        body.as_bytes(),
    )
}

fn start() -> (&'static str, Value) {
    (
        "start",
        json!({ "status": "streaming started", "text": "Hello there." }),
    )
}

fn chunk(index: u32, audio: &[u8]) -> (&'static str, Value) {
    let audio = STANDARD.encode(audio);
    (
        "chunk",
        json!({ "chunk_index": index, "audio": audio, "is_final": false }),
    )
}

fn complete() -> (&'static str, Value) {
    (
        "complete",
        json!({ "chunk_index": 2, "audio": "", "is_final": true }),
    )
}

/// The audio of `speech`, or the error it ends with.
async fn all(mut speech: SpeechStream) -> Result<Vec<u8>, ProviderError> {
    let mut audio = Vec::new();
    while let Some(piece) = speech.audio.next().await? {
        audio.extend_from_slice(&piece);
    }
    Ok(audio)
}

#[tokio::test]
async fn the_chunks_are_given_in_order_as_a_wav_file() {
    let server = replay(&events(&[
        start(),
        chunk(0, b"aabb"),
        chunk(1, b"ccdd"),
        complete(),
    ]))
    .await;
    let request = TtsRequest {
        instructions: Some("cheerfully".into()),
        ..tts_request()
    };

    let speech = provider(&server).stream(request).await.unwrap();

    assert!(speech.as_made);
    assert_eq!(speech.format, AudioFormat::Wav);
    assert_eq!(speech.ignored, [TtsField::Instructions]);
    let audio = all(speech).await.unwrap();
    assert!(audio.starts_with(b"RIFF"));
    assert!(audio.ends_with(b"aabbccdd"));
    assert_eq!(audio.len(), 44 + 8);
    let seen = server.last_request().unwrap();
    assert!(seen.path.ends_with("/api/v1/tts/sse"), "{}", seen.path);
    assert!(seen.header_names.contains(&"x-api-key-id".to_owned()));
    let body: Value = serde_json::from_slice(&seen.body).unwrap();
    assert_eq!(
        body["audio_config"],
        json!({ "sample_rate": 24_000, "num_channels": 1, "sample_width": 2,
                "encoding": "pcm_s16le", "container": "raw" })
    );
    assert_eq!(body["text"], "Hello there.");
    assert_eq!(body["language"], "auto");
}

#[tokio::test]
async fn pcm_and_mp3_are_given_as_they_come() {
    let pcm = AudioFormat::Pcm16 {
        sample_rate: 16_000,
    };
    for (format, container) in [(pcm, "raw"), (AudioFormat::Mp3, "mp3")] {
        let server = replay(&events(&[chunk(0, b"ID3 one"), complete()])).await;
        let request = TtsRequest {
            format,
            ..tts_request()
        };
        let speech = provider(&server).stream(request).await.unwrap();
        assert_eq!(all(speech).await.unwrap(), b"ID3 one");
        let body: Value = serde_json::from_slice(&server.last_request().unwrap().body).unwrap();
        assert_eq!(body["audio_config"]["container"], container);
    }
}

#[tokio::test]
async fn opus_is_a_whole_answer() {
    let server = replay(&answer(200, &[("content-type", "audio/ogg")], b"OggS")).await;
    let request = TtsRequest {
        format: AudioFormat::Opus,
        ..tts_request()
    };

    let speech = provider(&server).stream(request).await.unwrap();

    assert!(!speech.as_made);
    assert_eq!(all(speech).await.unwrap(), b"OggS");
    let seen = server.last_request().unwrap();
    assert!(seen.path.ends_with("/inference"), "{}", seen.path);
}

#[tokio::test]
async fn a_final_chunk_with_audio_ends_the_speech() {
    let last = json!({ "chunk_index": 0, "audio": STANDARD.encode(b"aabb"), "is_final": true });
    let server = replay(&events(&[("chunk", last)])).await;
    let request = TtsRequest {
        format: AudioFormat::Mp3,
        ..tts_request()
    };

    let speech = provider(&server).stream(request).await.unwrap();

    assert_eq!(all(speech).await.unwrap(), b"aabb");
}

/// The error of an answer of `sent`.
async fn error_of(sent: &[(&str, Value)]) -> ProviderError {
    let server = replay(&events(sent)).await;
    let speech = provider(&server).stream(tts_request()).await.unwrap();
    all(speech).await.unwrap_err()
}

#[tokio::test]
async fn an_error_event_is_read_as_an_error_body_without_the_key() {
    let key = "speakmux-test-credential";
    let flat = json!({ "success": false, "message": format!("bad key {key}"), "status_code": 401 });
    let error = error_of(&[start(), ("error", flat)]).await;
    assert_eq!(error.kind(), ErrorKind::Auth);
    assert_eq!(error.message(), "bad key [redacted]");

    let limited = json!({ "detail": {
        "error_code": "RATE_LIMITED", "message": "one at a time", "status_code": 429 } });
    let error = error_of(&[chunk(0, b"aabb"), ("error", limited)]).await;
    assert_eq!(error.kind(), ErrorKind::Quota);

    for unknown in [
        json!({}),
        json!("broken"),
        json!({ "status_code": 999_999 }),
    ] {
        let error = error_of(&[("error", unknown)]).await;
        assert_eq!(error.kind(), ErrorKind::Upstream);
        assert_eq!(
            error.message(),
            "the provider reported an error while it spoke"
        );
    }
}

#[tokio::test]
async fn speech_that_is_cut_short_or_cannot_be_read_is_an_error() {
    let cases = [
        (vec![start(), chunk(0, b"aabb")], ErrorKind::Transport),
        (vec![start(), complete()], ErrorKind::InvalidResponse),
        (
            vec![("chunk", json!({ "audio": "not base64!" }))],
            ErrorKind::InvalidResponse,
        ),
        (
            vec![("chunk", json!({ "audio": 7 }))],
            ErrorKind::InvalidResponse,
        ),
    ];
    for (sent, kind) in cases {
        assert_eq!(error_of(&sent).await.kind(), kind, "{sent:?}");
    }
}

#[tokio::test]
async fn an_error_answer_and_json_are_errors_before_any_audio() {
    let limited = json!({ "detail": { "error_code": "RATE_LIMITED", "message": "m" } });
    for (status, body, kind) in [
        (429, limited, ErrorKind::Quota),
        (200, json!({ "success": true }), ErrorKind::InvalidResponse),
    ] {
        let server = replay(&json_answer(status, &body)).await;
        let error = provider(&server).stream(tts_request()).await.unwrap_err();
        assert_eq!(error.kind(), kind);
    }
}
