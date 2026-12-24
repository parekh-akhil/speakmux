//! Speech passed on while Deepgram makes it: the request, the pieces, and
//! what is known before the first.

use std::time::Duration;

use bytes::Bytes;
use serde_json::json;
use speakmux_core::speech::{
    AudioFormat, Credential, ErrorKind, ProviderContext, TtsField, TtsProvider, TtsRequest,
    http_client,
};
use speakmux_core::testkit::{Chunk, ChunkServer, replay, silent};

use super::super::{Deepgram, provider_at};
use super::{answer, json_answer, provider, tts_request};

fn streaming_from(server: &ChunkServer) -> Deepgram {
    let context = ProviderContext::new(http_client().unwrap(), Credential::new("key".to_owned()));
    provider_at(server.url(), context)
}

#[tokio::test]
async fn the_request_is_that_of_a_whole_answer_and_the_id_is_kept() {
    let request = TtsRequest {
        format: AudioFormat::Mp3,
        language: Some("en".into()),
        ..tts_request()
    };
    let server = replay(&answer(
        200,
        &[("content-type", "audio/mpeg"), ("dg-request-id", "abc")],
        b"ID3 sound",
    ))
    .await;
    let provider = provider(&server);
    provider.synthesize(request.clone()).await.unwrap();
    let whole = server.last_request().unwrap();

    let mut speech = provider.stream(request).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!((&seen.path, &seen.query), (&whole.path, &whole.query));
    assert_eq!(seen.body, whole.body);
    assert!(speech.as_made);
    assert_eq!(speech.format, AudioFormat::Mp3);
    assert_eq!(speech.ignored, [TtsField::Language]);
    assert_eq!(speech.provider_requests, ["abc"]);
    assert_eq!(speech.audio.next().await.unwrap().unwrap(), "ID3 sound");
    assert_eq!(speech.audio.next().await.unwrap(), None);
    assert_eq!(speech.audio.tokens(), None);
}

#[tokio::test]
async fn the_first_sound_comes_before_the_speech_is_finished() {
    let body = vec![
        Chunk::Send(Bytes::from_static(b"one")),
        Chunk::Wait(Duration::from_secs(60)),
    ];
    let server = ChunkServer::start(200, "audio/mpeg", body).await;
    let request = TtsRequest {
        format: AudioFormat::Mp3,
        ..tts_request()
    };
    let first = async {
        let mut speech = streaming_from(&server).stream(request).await.unwrap();
        speech.audio.next().await.unwrap().unwrap()
    };

    let first = tokio::time::timeout(Duration::from_secs(10), first).await;

    assert_eq!(first.unwrap(), "one");
}

#[tokio::test]
async fn an_error_answer_and_json_are_errors_before_any_audio() {
    let quota = json_answer(
        429,
        &json!({ "err_code": "TOO_MANY_REQUESTS", "err_msg": "Slow down" }),
    );
    let json = json_answer(200, &json!({ "ok": true }));
    for (recording, kind) in [
        (quota, ErrorKind::Quota),
        (json, ErrorKind::InvalidResponse),
    ] {
        let server = replay(&recording).await;
        let error = provider(&server).stream(tts_request()).await.unwrap_err();
        assert_eq!(error.kind(), kind);
    }
}

#[tokio::test]
async fn what_a_whole_answer_refuses_is_refused_before_sending() {
    let server = silent().await;
    let refused = [
        TtsRequest {
            format: AudioFormat::Ogg,
            ..tts_request()
        },
        TtsRequest {
            speed: Some(3.0),
            ..tts_request()
        },
        TtsRequest {
            voice: "nobody".into(),
            ..tts_request()
        },
    ];
    for request in refused {
        let error = provider(&server).stream(request).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
    }
    assert!(server.last_request().is_none());
}
