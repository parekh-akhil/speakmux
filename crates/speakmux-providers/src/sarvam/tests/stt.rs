//! Transcription: the form the adapter sends, what it refuses before sending,
//! and how it reads the answer.

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, SttDetail, SttProvider, SttRequest,
};
use speakmux_core::testkit::{replay, silent, test_context};
use url::Url;

use super::super::{BASE_URL, answered_language, language_code};
use super::{MODEL, OLDER_MODEL, json_answer, provider, short_case};

/// A request with no language, no prompt and no timings.
fn request() -> SttRequest {
    SttRequest {
        language: None,
        ..short_case().request()
    }
}

/// A transcription answer as Sarvam's page shows it, with `more` added.
fn transcribed(more: &Value) -> Value {
    let mut body = json!({ "request_id": "0000", "transcript": "नमस्ते", "language_code": "hi-IN" });
    for (name, value) in more.as_object().unwrap() {
        body[name] = value.clone();
    }
    body
}

/// The text fields of the form the adapter sends for `request`.
async fn sent(request: SttRequest) -> Vec<(String, String)> {
    let timings = json!({ "words": [], "segments": [] });
    let server = replay(&json_answer(200, &transcribed(&timings))).await;
    provider(&server).transcribe(request).await.unwrap();
    let mut fields = server.last_request().unwrap().fields();
    fields.retain(|(name, _)| name != "file");
    fields
}

fn fields(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn the_base_url_is_a_url_and_the_provider_builds() {
    assert!(Url::parse(BASE_URL).is_ok());
    assert!(super::super::provider(test_context()).is_ok());
}

#[test]
fn a_language_is_written_as_sarvam_names_it_and_read_back() {
    for (code, named) in [
        ("hi", "hi-IN"),
        ("GU", "gu-IN"),
        ("en-US", "en-IN"),
        ("kok", "kok-IN"),
        ("or", "od-IN"),
        ("or-IN", "od-IN"),
        ("od-IN", "od-IN"),
    ] {
        assert_eq!(language_code(code).as_deref(), Some(named), "{code}");
    }
    assert_eq!(language_code("  "), None);
    assert_eq!(answered_language("od-IN").as_deref(), Some("or-IN"));
    assert_eq!(answered_language("hi-IN").as_deref(), Some("hi-IN"));
    assert_eq!(answered_language(""), None);
}

#[tokio::test]
async fn a_plain_transcription_sends_the_clip_with_the_key_in_its_header() {
    let server = replay(&json_answer(200, &transcribed(&json!({})))).await;

    let transcript = provider(&server).transcribe(request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert!(seen.path.ends_with("/speech-to-text"), "{}", seen.path);
    let names = &seen.header_names;
    assert!(names.contains(&"api-subscription-key".to_owned()));
    assert!(!names.contains(&"authorization".to_owned()));
    let body = String::from_utf8_lossy(&seen.body);
    assert!(body.contains("name=\"file\"; filename=\"audio.wav\""));
    assert!(body.contains("audio/wav"));
    assert_eq!(transcript.text, "नमस्ते");
    assert_eq!(transcript.language.as_deref(), Some("hi-IN"));
    assert_eq!(transcript.duration_seconds, None);
    assert_eq!(transcript.confidence, None);
    assert!(transcript.segments.is_empty() && transcript.words.is_empty());
}

#[tokio::test]
async fn the_form_holds_what_the_request_asks_for() {
    assert_eq!(
        sent(request()).await,
        fields(&[
            ("model", MODEL),
            ("mode", "transcribe"),
            ("language_code", "unknown"),
        ])
    );
    let everything = SttRequest {
        language: Some("or".into()),
        prompt: Some("New Delhi, Deshmukh\nSabarmati, ".into()),
        detail: SttDetail::Words,
        ..request()
    };
    assert_eq!(
        sent(everything).await,
        fields(&[
            ("model", MODEL),
            ("mode", "transcribe"),
            ("language_code", "od-IN"),
            ("timestamp_granularity", "word"),
            ("keyterms", r#"["New Delhi","Deshmukh","Sabarmati"]"#),
        ])
    );
    let older = SttRequest {
        model: OLDER_MODEL.into(),
        detail: SttDetail::Segments,
        prompt: Some(" , ".into()),
        ..request()
    };
    assert_eq!(
        sent(older).await,
        fields(&[
            ("model", OLDER_MODEL),
            ("mode", "transcribe"),
            ("language_code", "unknown"),
            ("timestamp_granularity", "segment"),
        ])
    );
}

#[tokio::test]
async fn opus_goes_as_ogg() {
    let server = replay(&json_answer(200, &transcribed(&json!({})))).await;
    let opus = SttRequest {
        audio: AudioInput {
            bytes: Bytes::from_static(b"OggS"),
            format: AudioFormat::Opus,
        },
        ..request()
    };
    provider(&server).transcribe(opus).await.unwrap();
    let body = server.last_request().unwrap().body;
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("filename=\"audio.ogg\"") && body.contains("audio/ogg"));
}

#[tokio::test]
async fn what_sarvam_does_not_have_is_refused_before_anything_is_sent() {
    let older = |request: SttRequest| SttRequest {
        model: OLDER_MODEL.into(),
        ..request
    };
    let detail = |detail| SttRequest {
        detail,
        ..request()
    };
    let raw = SttRequest {
        audio: AudioInput {
            bytes: Bytes::from_static(b"\0\0"),
            format: AudioFormat::Pcm16 {
                sample_rate: 16_000,
            },
        },
        ..request()
    };
    let prompted = SttRequest {
        prompt: Some("Deshmukh".into()),
        ..request()
    };
    let lacking = ErrorKind::UnsupportedCapability;
    for (request, kind) in [
        (raw, ErrorKind::UnsupportedFormat),
        (detail(SttDetail::WordsAndSegments), lacking),
        (older(detail(SttDetail::Words)), lacking),
        (older(prompted), lacking),
    ] {
        let server = silent().await;
        let error = provider(&server).transcribe(request).await.unwrap_err();
        assert_eq!(error.kind(), kind, "{error}");
        assert!(server.last_request().is_none());
    }
}

#[tokio::test]
async fn words_and_segments_are_read_and_a_word_with_no_times_is_left_out() {
    let words = json!({ "words": [
        { "text": "नमस्ते", "start": 0.1, "end": 0.5 },
        { "text": "जी", "start": null, "end": null },
    ]});
    let server = replay(&json_answer(200, &transcribed(&words))).await;
    let asked = SttRequest {
        detail: SttDetail::Words,
        ..request()
    };
    let transcript = provider(&server).transcribe(asked).await.unwrap();
    assert_eq!(transcript.words.len(), 1);
    assert_eq!(transcript.words[0].word, "नमस्ते");
    assert!(transcript.segments.is_empty());
    // The length of the WAV clip, which Sarvam does not give.
    assert!(transcript.duration_seconds.unwrap() > 1.0);

    let segments = json!({ "segments": [{ "text": "नमस्ते", "start": 0.0, "end": 2.5 }] });
    let server = replay(&json_answer(200, &transcribed(&segments))).await;
    let asked = SttRequest {
        detail: SttDetail::Segments,
        ..request()
    };
    let transcript = provider(&server).transcribe(asked).await.unwrap();
    assert_eq!(transcript.segments.len(), 1);
    assert!((transcript.segments[0].end - 2.5).abs() < 1e-9);
    assert!(transcript.words.is_empty());
}

#[tokio::test]
async fn the_language_is_the_one_sent_when_sarvam_names_none() {
    let none = json!({ "language_code": null });
    let server = replay(&json_answer(200, &transcribed(&none))).await;
    let asked = SttRequest {
        language: Some("or".into()),
        ..request()
    };
    let transcript = provider(&server).transcribe(asked).await.unwrap();
    assert_eq!(transcript.language.as_deref(), Some("or-IN"));
}

#[tokio::test]
async fn an_answer_that_cannot_be_read_is_an_invalid_response() {
    let segment = json!({ "segments": [{ "text": "a" }] });
    for (body, detail) in [
        (json!({ "language_code": "hi-IN" }), SttDetail::Text),
        (transcribed(&json!({})), SttDetail::Words),
        (transcribed(&segment), SttDetail::Segments),
        (transcribed(&json!({ "words": 3 })), SttDetail::Words),
    ] {
        let server = replay(&json_answer(200, &body)).await;
        let asked = SttRequest {
            detail,
            ..request()
        };
        let error = provider(&server).transcribe(asked).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidResponse, "{body}");
    }
}
