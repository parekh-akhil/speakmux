//! A voice made from a recording: what is sent, what comes back, and speech
//! with it. The answers are written by hand from Gnani's pages; no live call
//! was recorded yet.

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, ProviderError, Refusal, TtsField, TtsProvider, TtsRequest,
};
use speakmux_core::testkit::{replay, silent};

use super::super::voices::CLONED;
use super::{WAV, answer, json_answer, provider, tts_request};

fn print() -> Value {
    json!({ "embedding": "gD8APw==", "shape": [1, 768], "dtype": "torch.bfloat16" })
}

fn sample(format: AudioFormat) -> AudioInput {
    AudioInput {
        bytes: Bytes::from_static(WAV),
        format,
    }
}

/// A request for speech with `voice` on the model for cloned voices.
fn speech_with(voice: &str) -> TtsRequest {
    TtsRequest {
        model: CLONED.into(),
        voice: voice.into(),
        format: AudioFormat::Mp3,
        ..tts_request()
    }
}

#[tokio::test]
async fn a_recording_becomes_the_voice_of_a_request() {
    let made = json!({
        "success": true,
        "message": "Voice clone embeddings generated successfully",
        "data": { "voice_clone_embedding": print() },
    });
    let server = replay(&json_answer(200, &made)).await;
    let voice = provider(&server)
        .clone_voice(sample(AudioFormat::Wav))
        .await
        .unwrap();
    let seen = server.last_request().unwrap();
    assert!(
        seen.path.ends_with("/api/v1/tts/voice-clone/embeddings"),
        "{}",
        seen.path
    );
    assert!(seen.header_names.contains(&"x-api-key-id".to_owned()));
    let form = String::from_utf8_lossy(&seen.body);
    assert!(
        form.contains("name=\"audio_file\"; filename=\"audio.wav\""),
        "{form}"
    );
    assert_eq!(serde_json::from_str::<Value>(&voice).unwrap(), print());

    let server = replay(&answer(200, &[("content-type", "audio/mpeg")], b"ID3\x04")).await;
    let request = TtsRequest {
        language: Some("hi".into()),
        instructions: Some("Slowly.".into()),
        speed: Some(1.0),
        ..speech_with(&voice)
    };
    let speech = provider(&server).synthesize(request).await.unwrap();
    let body: Value = serde_json::from_slice(&server.last_request().unwrap().body).unwrap();
    assert_eq!(
        body,
        json!({
            "text": "Hello there.",
            "model": CLONED,
            "speaker_embedding": print(),
            "audio_config": {
                "sample_rate": 24_000, "num_channels": 1, "sample_width": 2,
                "encoding": "linear_pcm", "container": "mp3", "bitrate": "128k",
            },
        })
    );
    assert_eq!(speech.ignored, [TtsField::Instructions, TtsField::Language]);
}

#[tokio::test]
async fn an_answer_without_a_voice_and_a_refusal_are_errors() {
    let empty = json!({ "embedding": "", "shape": [1, 768], "dtype": "torch.bfloat16" });
    for body in [
        json!({ "success": true }),
        json!({ "data": { "voice_clone_embedding": empty } }),
    ] {
        let server = replay(&json_answer(200, &body)).await;
        let error = provider(&server)
            .clone_voice(sample(AudioFormat::Mp3))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidResponse, "{body}");
    }
    let refused = json!({ "detail": {
        "error_code": "SCOPE_NOT_ALLOWED", "message": "No access.", "status_code": 403,
    } });
    let server = replay(&json_answer(403, &refused)).await;
    let error = provider(&server)
        .clone_voice(sample(AudioFormat::Mp3))
        .await
        .unwrap_err();
    assert_eq!(
        (error.kind(), error.message()),
        (ErrorKind::Auth, "No access.")
    );
}

#[tokio::test]
async fn what_gnani_does_not_take_is_refused_before_sending() {
    let server = silent().await;
    let gnani = provider(&server);
    let error = gnani
        .clone_voice(sample(AudioFormat::Flac))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);

    let unknown = |error: ProviderError| error.refusal() == Some(Refusal::UnknownVoice);
    for voice in ["", "Avinash", "{}"] {
        let error = gnani.synthesize(speech_with(voice)).await.unwrap_err();
        assert!(unknown(error), "{voice:?}");
    }
    let request = TtsRequest {
        speed: Some(1.1),
        ..speech_with(&print().to_string())
    };
    let error = gnani.synthesize(request).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
    assert!(server.last_request().is_none());
}

#[test]
fn a_voice_made_from_a_recording_is_not_printed() {
    let long = print().to_string().repeat(8);
    let shown = format!("{:?}", speech_with(&long));
    assert!(!shown.contains("embedding"), "{shown}");
}
