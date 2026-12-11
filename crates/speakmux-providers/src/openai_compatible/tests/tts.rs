//! Synthesis and the voice list: the request the adapter sends and the answer
//! it reads.

use serde_json::json;
use speakmux_core::speech::{AudioFormat, ErrorKind, TtsProvider, TtsRequest, Voice};
use speakmux_core::testkit::{replay, silent, test_context};

use super::super::{OpenAiCompatible, VendorOptions};
use super::{WAV, answer, json_answer, pairs, provider, provider_with, tts_request};

fn wav_answer() -> speakmux_core::testkit::Recording {
    answer(200, &[("content-type", "audio/wav")], WAV)
}

#[tokio::test]
async fn synthesize_sends_the_json_fields_without_a_speed_and_returns_the_audio() {
    let server = replay(&wav_answer()).await;

    let speech = provider(&server).synthesize(tts_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/audio/speech");
    assert!(seen.header_names.contains(&"authorization".to_owned()));
    assert!(seen.header_names.contains(&"content-type".to_owned()));
    let mut fields = seen.fields();
    fields.sort();
    assert_eq!(
        fields,
        pairs(&[
            ("input", "Hello there."),
            ("model", "speech-test"),
            ("response_format", "wav"),
            ("voice", "ava"),
        ])
    );
    assert_eq!(speech.audio.as_ref(), WAV);
    assert_eq!(speech.format, AudioFormat::Wav);
}

#[tokio::test]
async fn the_speed_is_sent_when_set() {
    let server = replay(&wav_answer()).await;
    let request = TtsRequest {
        speed: Some(1.25),
        ..tts_request()
    };

    provider(&server).synthesize(request).await.unwrap();

    let fields = server.last_request().unwrap().fields();
    assert!(fields.contains(&("speed".to_owned(), "1.25".to_owned())));
}

#[tokio::test]
async fn the_response_format_is_the_name_of_the_requested_format() {
    let pcm = AudioFormat::Pcm16 {
        sample_rate: 16_000,
    };
    let formats = [
        (AudioFormat::Wav, "wav"),
        (AudioFormat::Mp3, "mp3"),
        (AudioFormat::Flac, "flac"),
        (AudioFormat::Opus, "opus"),
        (pcm, "pcm"),
    ];
    let server = replay(&answer(200, &[], b"audio-bytes")).await;
    for (format, name) in formats {
        let request = TtsRequest {
            format,
            ..tts_request()
        };

        let speech = provider(&server).synthesize(request).await.unwrap();

        let fields = server.last_request().unwrap().fields();
        let sent = ("response_format".to_owned(), name.to_owned());
        assert!(fields.contains(&sent), "{fields:?}");
        assert_eq!(speech.format, format);
        assert_eq!(speech.audio.as_ref(), b"audio-bytes");
    }
}

#[tokio::test]
async fn a_json_answer_to_synthesis_is_an_invalid_response_that_hides_the_body() {
    let body = json!({ "status": "queued", "note": "private-words" });
    for content_type in ["application/json", "application/json; charset=utf-8"] {
        let recording = answer(
            200,
            &[("content-type", content_type)],
            body.to_string().as_bytes(),
        );
        let server = replay(&recording).await;

        let error = provider(&server)
            .synthesize(tts_request())
            .await
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::InvalidResponse, "{content_type}");
        assert_eq!(error.status(), Some(200));
        assert!(!error.to_string().contains("private-words"), "{error}");
    }
}

#[tokio::test]
async fn an_empty_answer_to_synthesis_is_an_invalid_response() {
    let server = replay(&answer(200, &[("content-type", "audio/wav")], b"")).await;

    let error = provider(&server)
        .synthesize(tts_request())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
}

#[tokio::test]
async fn a_rejected_synthesis_is_mapped_like_any_other_error() {
    let body = json!({ "error": { "message": "no such voice" } });
    let server = replay(&json_answer(400, &body)).await;

    let error = provider(&server)
        .synthesize(tts_request())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert_eq!(error.to_string(), "no such voice");
}

#[tokio::test]
async fn the_speech_url_is_the_same_with_or_without_a_final_slash() {
    for base in ["v1", "v1/"] {
        let server = replay(&wav_answer()).await;
        let base_url = server.url().join(&format!("/{base}")).unwrap();
        let provider = OpenAiCompatible::new(base_url, test_context(), VendorOptions::default());

        provider.synthesize(tts_request()).await.unwrap();

        let seen = server.last_request().unwrap();
        assert_eq!(seen.path, "/v1/audio/speech", "{base}");
    }
}

#[tokio::test]
async fn voices_returns_the_configured_list_without_a_request() {
    let voices = vec![
        Voice {
            id: "ava".into(),
            name: "Ava".into(),
            languages: vec!["en".into()],
        },
        Voice {
            id: "ben".into(),
            name: "Ben".into(),
            languages: Vec::new(),
        },
    ];
    let options = VendorOptions {
        voices: voices.clone(),
        ..VendorOptions::default()
    };
    let server = silent().await;

    let listed = provider_with(&server, options)
        .voices("speech-test")
        .await
        .unwrap();

    assert_eq!(listed, voices);
    assert!(server.last_request().is_none());
}

#[tokio::test]
async fn the_default_options_have_no_voices_and_refuse_nothing() {
    let options = VendorOptions::default();
    assert!(options.voices.is_empty());
    assert!(options.unsupported.is_empty());

    let server = silent().await;
    let listed = provider(&server).voices("speech-test").await.unwrap();
    assert!(listed.is_empty());
}
