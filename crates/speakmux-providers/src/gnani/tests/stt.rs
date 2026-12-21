//! Transcription: the form the adapter sends, what it refuses before sending,
//! and how it reads Gnani's answer.

use bytes::Bytes;
use serde_json::json;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, SttDetail, SttProvider, SttRequest,
};
use speakmux_core::testkit::{replay, silent, test_context};
use url::Url;

use super::super::{BASE_URL, language_code};
use super::{MODEL, OLDER_MODEL, json_answer, provider, stt_request, transcribed};

/// The text fields of the form the adapter sends for `request`, by name.
async fn sent(request: SttRequest) -> Vec<(String, String)> {
    let server = replay(&json_answer(200, &transcribed("नमस्ते"))).await;
    provider(&server).transcribe(request).await.unwrap();
    server.last_request().unwrap().fields()
}

/// The value of the field `name` of `fields`, when there is one.
fn field<'a>(fields: &'a [(String, String)], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(field, _)| field == name)
        .map(|(_, value)| value.as_str())
}

#[test]
fn the_base_url_is_a_url_and_the_provider_builds() {
    assert_eq!(
        Url::parse(BASE_URL).unwrap().as_str(),
        "https://api.vachana.ai/"
    );
    assert!(super::super::provider(test_context()).is_ok());
}

#[test]
fn a_language_is_written_as_gnani_names_it() {
    assert_eq!(language_code("hi").as_deref(), Some("hi-IN"));
    assert_eq!(language_code("GU").as_deref(), Some("gu-IN"));
    assert_eq!(language_code("hi-in").as_deref(), Some("hi-IN"));
    assert_eq!(language_code("en-IN").as_deref(), Some("en-IN"));
    assert_eq!(language_code("HI-EN").as_deref(), Some("hi-en"));
    assert_eq!(language_code("  "), None);
}

#[tokio::test]
async fn a_plain_transcription_sends_the_clip_with_the_key_in_its_header() {
    let server = replay(&json_answer(200, &transcribed("नमस्ते"))).await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert!(seen.path.ends_with("/stt/v3"), "{}", seen.path);
    assert_eq!(seen.query, None);
    assert!(seen.header_names.contains(&"x-api-key-id".to_owned()));
    assert!(!seen.header_names.contains(&"authorization".to_owned()));
    let body = String::from_utf8_lossy(&seen.body);
    assert!(
        body.contains("name=\"audio_file\"; filename=\"audio.wav\""),
        "{body}"
    );
    assert!(body.contains("audio/wav"), "{body}");
    let fields = seen.fields();
    assert_eq!(field(&fields, "language_code"), Some("indic-auto"));
    assert_eq!(field(&fields, "format"), Some("transcribe"));
    assert_eq!(field(&fields, "model"), Some(MODEL));
    assert_eq!(field(&fields, "keyterms"), None);
    assert_eq!(transcript.text, "नमस्ते");
    assert_eq!(transcript.language.as_deref(), Some("hi-IN"));
    assert_eq!(transcript.duration_seconds, None);
    assert_eq!(transcript.confidence, None);
    assert_eq!(transcript.tokens, None);
    assert!(transcript.segments.is_empty() && transcript.words.is_empty());
}

#[tokio::test]
async fn a_language_and_a_prompt_go_as_gnani_names_them() {
    let request = SttRequest {
        language: Some("gu".into()),
        prompt: Some("Deshmukh, Ahmedabad\nSabarmati, ".into()),
        ..stt_request()
    };

    let fields = sent(request).await;

    assert_eq!(field(&fields, "language_code"), Some("gu-IN"));
    assert_eq!(
        field(&fields, "keyterms"),
        Some("Deshmukh,Ahmedabad,Sabarmati")
    );
}

#[tokio::test]
async fn the_older_model_is_sent_no_model_and_its_language() {
    let request = SttRequest {
        model: OLDER_MODEL.into(),
        language: Some("hi".into()),
        ..stt_request()
    };

    let fields = sent(request).await;

    assert_eq!(field(&fields, "model"), None);
    assert_eq!(field(&fields, "language_code"), Some("hi-IN"));
    assert_eq!(field(&fields, "format"), Some("transcribe"));
}

#[tokio::test]
async fn opus_goes_as_ogg() {
    let server = replay(&json_answer(200, &transcribed("hi"))).await;
    let request = SttRequest {
        audio: AudioInput {
            bytes: Bytes::from_static(b"OggS"),
            format: AudioFormat::Opus,
        },
        ..stt_request()
    };

    provider(&server).transcribe(request).await.unwrap();

    let body = server.last_request().unwrap().body;
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("filename=\"audio.ogg\""), "{body}");
    assert!(body.contains("audio/ogg"), "{body}");
}

/// Each request that Gnani cannot serve is refused with `kind`, and nothing
/// reaches the server.
async fn refused(request: SttRequest, kind: ErrorKind) {
    let server = silent().await;
    let error = provider(&server).transcribe(request).await.unwrap_err();
    assert_eq!(error.kind(), kind, "{error}");
    assert!(error.refusal().is_some(), "{error}");
    assert!(server.last_request().is_none());
}

#[tokio::test]
async fn raw_pcm_and_webm_are_refused_before_sending() {
    for format in [
        AudioFormat::Pcm16 {
            sample_rate: 16_000,
        },
        AudioFormat::Webm,
    ] {
        let request = SttRequest {
            audio: AudioInput {
                bytes: Bytes::from_static(b"\0\0"),
                format,
            },
            ..stt_request()
        };
        refused(request, ErrorKind::UnsupportedFormat).await;
    }
}

#[tokio::test]
async fn timings_are_refused_before_sending() {
    for detail in [
        SttDetail::Segments,
        SttDetail::Words,
        SttDetail::WordsAndSegments,
    ] {
        let request = SttRequest {
            detail,
            ..stt_request()
        };
        refused(request, ErrorKind::UnsupportedCapability).await;
    }
}

#[tokio::test]
async fn the_older_model_needs_a_language_and_takes_no_prompt() {
    let no_language = SttRequest {
        model: OLDER_MODEL.into(),
        ..stt_request()
    };
    refused(no_language, ErrorKind::UnsupportedCapability).await;

    let prompted = SttRequest {
        model: OLDER_MODEL.into(),
        language: Some("hi".into()),
        prompt: Some("Deshmukh".into()),
        ..stt_request()
    };
    refused(prompted, ErrorKind::UnsupportedCapability).await;

    // A prompt with no terms is no prompt.
    let blank = SttRequest {
        model: OLDER_MODEL.into(),
        language: Some("hi".into()),
        prompt: Some(" , ".into()),
        ..stt_request()
    };
    sent(blank).await;
}

/// The error a plain transcription gets for a successful `body`.
async fn read_error(body: &serde_json::Value) -> speakmux_core::speech::ProviderError {
    let server = replay(&json_answer(200, body)).await;
    provider(&server)
        .transcribe(stt_request())
        .await
        .unwrap_err()
}

#[tokio::test]
async fn an_answer_that_says_it_failed_or_was_cut_short_is_upstream() {
    let failed = read_error(&json!({ "success": false, "transcript": "" })).await;
    assert_eq!(failed.kind(), ErrorKind::Upstream);

    let mut cut = transcribed("half of it");
    cut["truncated"] = json!(true);
    let cut = read_error(&cut).await;
    assert_eq!(cut.kind(), ErrorKind::Upstream);
    assert!(!cut.to_string().contains("half of it"));
}

#[tokio::test]
async fn an_answer_without_a_transcript_is_invalid() {
    let error = read_error(&json!({ "success": true })).await;
    assert_eq!(error.kind(), ErrorKind::InvalidResponse);

    let server = replay(&super::answer(200, &[], b"not json")).await;
    let error = provider(&server)
        .transcribe(stt_request())
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
}

#[tokio::test]
async fn silence_is_an_empty_transcript_and_the_language_sent_is_kept() {
    let server = replay(&json_answer(
        200,
        &json!({ "success": true, "request_id": "0", "transcript": "" }),
    ))
    .await;
    let request = SttRequest {
        language: Some("gu".into()),
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    assert_eq!(transcript.text, "");
    assert_eq!(transcript.language.as_deref(), Some("gu-IN"));
}
