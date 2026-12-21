//! Speech: the body the adapter sends for each format, speed and language,
//! what it refuses before sending, and how it checks the audio that comes
//! back.

use serde_json::{Value, json};
use speakmux_core::speech::{AudioFormat, ErrorKind, TtsField, TtsProvider, TtsRequest};
use speakmux_core::testkit::{replay, silent};

use super::{
    OLDER_SPEECH_MODEL, OLDER_SPEECH_VOICE, SPEECH_MODEL, SPEECH_VOICE, answer, json_answer,
    provider, tts_request,
};

/// A WAV file of a few samples.
const WAV: &[u8] = b"RIFF\x2c\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\xc0\x5d\x00\x00\x80\xbb\x00\x00\x02\x00\x10\x00data\x04\x00\x00\x00\x00\x00\x00\x00";

/// The audio answer for `format`.
fn audio_for(format: AudioFormat) -> speakmux_core::testkit::Recording {
    match format {
        AudioFormat::Wav => answer(200, &[("content-type", "audio/wav")], WAV),
        AudioFormat::Mp3 => answer(200, &[("content-type", "audio/mpeg")], b"ID3\x04"),
        AudioFormat::Opus => answer(200, &[("content-type", "audio/ogg")], b"OggS"),
        _ => answer(
            200,
            &[("content-type", "application/octet-stream")],
            b"\0\0\0\0",
        ),
    }
}

/// The JSON body the adapter sends for `request`.
async fn sent(request: TtsRequest) -> Value {
    let server = replay(&audio_for(request.format)).await;
    provider(&server).synthesize(request).await.unwrap();
    serde_json::from_slice(&server.last_request().unwrap().body).unwrap()
}

#[tokio::test]
async fn a_wav_request_asks_for_24000_hz_and_finds_the_language() {
    let server = replay(&audio_for(AudioFormat::Wav)).await;

    let speech = provider(&server).synthesize(tts_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert!(
        seen.path.ends_with("/api/v1/tts/inference"),
        "{}",
        seen.path
    );
    assert!(seen.header_names.contains(&"x-api-key-id".to_owned()));
    let body: Value = serde_json::from_slice(&seen.body).unwrap();
    assert_eq!(
        body,
        json!({
            "text": "Hello there.",
            "model": SPEECH_MODEL,
            "voice": SPEECH_VOICE,
            "language": "auto",
            "audio_config": {
                "sample_rate": 24_000, "num_channels": 1, "sample_width": 2,
                "encoding": "linear_pcm", "container": "wav",
            },
        })
    );
    assert_eq!(speech.audio.as_ref(), WAV);
    assert_eq!(speech.format, AudioFormat::Wav);
    assert!(speech.ignored.is_empty());
    assert_eq!(speech.tokens, None);
}

#[tokio::test]
async fn each_format_asks_for_its_container() {
    let config = |format| async move {
        let body = sent(TtsRequest {
            format,
            ..tts_request()
        })
        .await;
        body["audio_config"].clone()
    };
    assert_eq!(
        config(AudioFormat::Pcm16 {
            sample_rate: 16_000
        })
        .await,
        json!({ "sample_rate": 16_000, "num_channels": 1, "sample_width": 2,
                "encoding": "pcm_s16le", "container": "raw" })
    );
    assert_eq!(
        config(AudioFormat::Mp3).await,
        json!({ "sample_rate": 24_000, "num_channels": 1, "sample_width": 2,
                "encoding": "linear_pcm", "container": "mp3", "bitrate": "128k" })
    );
    assert_eq!(
        config(AudioFormat::Opus).await,
        json!({ "sample_rate": 48_000, "num_channels": 1, "sample_width": 2,
                "encoding": "oggopus", "container": "ogg" })
    );
}

#[tokio::test]
async fn a_language_a_speed_and_instructions() {
    let request = TtsRequest {
        language: Some("hi".into()),
        speed: Some(1.2),
        instructions: Some("cheerfully".into()),
        ..tts_request()
    };
    let server = replay(&audio_for(AudioFormat::Wav)).await;

    let speech = provider(&server).synthesize(request).await.unwrap();

    let body: Value = serde_json::from_slice(&server.last_request().unwrap().body).unwrap();
    assert_eq!(body["language"], "hi-IN");
    let speed = body["speed"].as_f64().unwrap();
    assert!((speed - 1.2).abs() < 1e-6, "{speed}");
    assert_eq!(speech.ignored, [TtsField::Instructions]);

    let normal = sent(TtsRequest {
        speed: Some(1.0),
        language: Some("hi-en".into()),
        ..tts_request()
    })
    .await;
    assert!(normal.get("speed").is_none());
    assert_eq!(normal["language"], "hi-en");
}

#[tokio::test]
async fn the_older_model_takes_its_own_voices_and_speeds() {
    let body = sent(TtsRequest {
        model: OLDER_SPEECH_MODEL.into(),
        voice: OLDER_SPEECH_VOICE.into(),
        speed: Some(0.85),
        ..tts_request()
    })
    .await;
    assert_eq!(body["voice"], OLDER_SPEECH_VOICE);
    assert_eq!(body["model"], OLDER_SPEECH_MODEL);
}

/// `request` is refused with `kind`, and nothing reaches the server.
async fn refused(request: TtsRequest, kind: ErrorKind) {
    let server = silent().await;
    let error = provider(&server).synthesize(request).await.unwrap_err();
    assert_eq!(error.kind(), kind, "{error}");
    assert!(error.refusal().is_some(), "{error}");
    assert!(server.last_request().is_none());
}

#[tokio::test]
async fn what_gnani_cannot_give_is_refused_before_sending() {
    for format in [
        AudioFormat::Flac,
        AudioFormat::Ogg,
        AudioFormat::Webm,
        AudioFormat::M4a,
    ] {
        let request = TtsRequest {
            format,
            ..tts_request()
        };
        refused(request, ErrorKind::UnsupportedCapability).await;
    }
    let odd_rate = TtsRequest {
        format: AudioFormat::Pcm16 {
            sample_rate: 32_000,
        },
        ..tts_request()
    };
    refused(odd_rate, ErrorKind::UnsupportedFormat).await;
    for speed in [0.7, 1.25, f32::NAN] {
        let request = TtsRequest {
            speed: Some(speed),
            ..tts_request()
        };
        refused(request, ErrorKind::UnsupportedCapability).await;
    }
    let older_fast = TtsRequest {
        model: OLDER_SPEECH_MODEL.into(),
        voice: OLDER_SPEECH_VOICE.into(),
        speed: Some(1.2),
        ..tts_request()
    };
    refused(older_fast, ErrorKind::UnsupportedCapability).await;
}

#[tokio::test]
async fn a_voice_of_the_other_model_or_in_other_letters_is_refused() {
    for (model, voice) in [
        (SPEECH_MODEL, OLDER_SPEECH_VOICE),
        (OLDER_SPEECH_MODEL, SPEECH_VOICE),
        (SPEECH_MODEL, "avinash"),
    ] {
        let request = TtsRequest {
            model: model.into(),
            voice: voice.into(),
            ..tts_request()
        };
        refused(request, ErrorKind::UnsupportedCapability).await;
    }
}

#[tokio::test]
async fn audio_that_is_not_what_was_asked_is_invalid() {
    let cases = [
        (
            answer(
                200,
                &[("content-type", "application/json")],
                b"{\"success\":true}",
            ),
            AudioFormat::Wav,
        ),
        (
            answer(200, &[("content-type", "audio/wav")], b""),
            AudioFormat::Wav,
        ),
        (
            answer(200, &[("content-type", "audio/wav")], b"ID3\x04"),
            AudioFormat::Wav,
        ),
        (
            answer(200, &[("content-type", "application/octet-stream")], WAV),
            AudioFormat::Pcm16 {
                sample_rate: 24_000,
            },
        ),
    ];
    for (recording, format) in cases {
        let server = replay(&recording).await;
        let request = TtsRequest {
            format,
            ..tts_request()
        };
        let error = provider(&server).synthesize(request).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidResponse, "{format:?}");
    }
}

#[tokio::test]
async fn a_flat_error_of_speech_is_read() {
    let server = replay(&json_answer(
        400,
        &json!({ "success": false, "message": "voice not found", "status_code": 400 }),
    ))
    .await;
    let error = provider(&server)
        .synthesize(tts_request())
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert_eq!(error.to_string(), "voice not found");
}
