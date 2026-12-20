//! Answers to a transcription that the adapter reads, and those it refuses.

use serde_json::{Value, json};
use speakmux_core::speech::{ErrorKind, SttDetail, SttProvider, SttRequest, Transcript};
use speakmux_core::testkit::replay;

use super::{answer, json_answer, listened, provider, stt_request, with_channel};

/// What the adapter makes of `body`, asked for `detail`.
async fn read(body: &Value, detail: SttDetail) -> Result<Transcript, ErrorKind> {
    let server = replay(&json_answer(200, body)).await;
    let request = SttRequest {
        detail,
        ..stt_request()
    };
    provider(&server)
        .transcribe(request)
        .await
        .map_err(|error| {
            assert_eq!(error.status(), Some(200));
            error.kind()
        })
}

#[tokio::test]
async fn an_answer_without_a_channel_or_an_alternative_is_an_invalid_response() {
    let no_channel = json!({ "metadata": {}, "results": { "channels": [] } });
    let no_alternative = with_channel("alternatives", json!([]));
    let no_transcript = with_channel("alternatives", json!([{ "confidence": 0.5 }]));
    let no_results = json!({ "metadata": { "duration": 1.0 } });

    for body in [
        no_channel,
        no_alternative,
        no_transcript,
        no_results,
        json!([]),
    ] {
        let kind = read(&body, SttDetail::Text).await.unwrap_err();
        assert_eq!(kind, ErrorKind::InvalidResponse, "{body}");
    }
}

#[tokio::test]
async fn an_answer_that_is_not_json_is_an_invalid_response() {
    let server = replay(&answer(200, &[("content-type", "text/plain")], b"hello")).await;

    let error = provider(&server)
        .transcribe(stt_request())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
    assert!(!error.message().contains("hello"), "{error}");
}

#[tokio::test]
async fn silence_is_a_success_with_empty_text() {
    let mut body = listened();
    body["results"]["channels"][0]["alternatives"][0] =
        json!({ "transcript": "", "confidence": 0.0, "words": [] });

    let transcript = read(&body, SttDetail::Words).await.unwrap();

    assert_eq!(transcript.text, "");
    assert!(transcript.words.is_empty());
    assert_eq!(transcript.confidence, Some(0.0));
}

#[tokio::test]
async fn a_part_that_cannot_be_read_is_left_out_of_a_plain_transcription() {
    let mut body = with_channel("detected_language", json!(7));
    body["metadata"]["duration"] = json!(-1.0);
    body["results"]["channels"][0]["alternatives"][0]["confidence"] = json!(1.5);

    let transcript = read(&body, SttDetail::Text).await.unwrap();

    assert_eq!(transcript.text, "hello there");
    assert_eq!(transcript.language, None);
    assert_eq!(transcript.duration_seconds, None);
    assert_eq!(transcript.confidence, None);
}

#[tokio::test]
async fn a_part_that_cannot_be_read_fails_a_transcription_with_timings() {
    let mut unreadable_words = listened();
    unreadable_words["results"]["channels"][0]["alternatives"][0]["words"] =
        json!([{ "word": "hello", "start": "soon" }]);
    let mut unreadable_utterances = listened();
    unreadable_utterances["results"]["utterances"] = json!({ "start": 0 });
    let unreadable_language = with_channel("detected_language", json!(["hi"]));
    let mut unreadable_confidence = listened();
    unreadable_confidence["results"]["channels"][0]["alternatives"][0]["confidence"] =
        json!("high");

    let cases = [
        (unreadable_words, SttDetail::Words),
        (unreadable_utterances, SttDetail::Segments),
        (unreadable_language, SttDetail::Segments),
        (unreadable_confidence, SttDetail::Words),
    ];
    for (body, detail) in cases {
        let kind = read(&body, detail).await.unwrap_err();
        assert_eq!(kind, ErrorKind::InvalidResponse, "{body}");
    }
}

#[tokio::test]
async fn words_are_not_read_unless_asked_for() {
    let mut body = listened();
    body["results"]["channels"][0]["alternatives"][0]["words"] = json!("not a list");
    body["results"]["utterances"] = json!("not a list");

    let transcript = read(&body, SttDetail::Text).await.unwrap();

    assert!(transcript.words.is_empty());
    assert!(transcript.segments.is_empty());
}

#[tokio::test]
async fn missing_timings_give_empty_lists() {
    let mut body = listened();
    let alternative = &mut body["results"]["channels"][0]["alternatives"][0];
    alternative.as_object_mut().unwrap().remove("words");
    body["results"]
        .as_object_mut()
        .unwrap()
        .remove("utterances");

    let transcript = read(&body, SttDetail::Words).await.unwrap();

    assert!(transcript.words.is_empty());
    assert!(transcript.segments.is_empty());
}

#[tokio::test]
async fn an_empty_detected_language_gives_the_language_sent() {
    let server = replay(&json_answer(
        200,
        &with_channel("detected_language", json!("")),
    ))
    .await;
    let request = SttRequest {
        language: Some("en".into()),
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    assert_eq!(transcript.language.as_deref(), Some("en"));
}
