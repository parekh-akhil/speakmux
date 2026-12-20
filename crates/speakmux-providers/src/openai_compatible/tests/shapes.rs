//! Transcription answers in a shape the adapter must not take for a
//! transcript, durations it must not take for a length of time, and the one
//! request it sends for words with or without segments.

use serde_json::json;
use speakmux_core::speech::{ErrorKind, SttDetail, SttProvider, SttRequest};
use speakmux_core::testkit::replay;

use super::{answer, json_answer, provider, stt_request};

const DETAILS: [SttDetail; 4] = [
    SttDetail::Text,
    SttDetail::Segments,
    SttDetail::Words,
    SttDetail::WordsAndSegments,
];

fn request(detail: SttDetail) -> SttRequest {
    SttRequest {
        detail,
        ..stt_request()
    }
}

#[tokio::test]
async fn a_success_that_is_not_a_json_object_is_an_invalid_response_in_every_mode() {
    let bodies = [
        r#"["private-words"]"#,
        r#"["private-words", 1, 2]"#,
        r#"["private-words", "en", 1.5, [], []]"#,
        r#""private-words""#,
        "7",
        "null",
    ];
    for detail in DETAILS {
        for body in bodies {
            let headers = [("content-type", "application/json")];
            let server = replay(&answer(200, &headers, body.as_bytes())).await;

            let result = provider(&server).transcribe(request(detail)).await;

            let error = match result {
                Ok(transcript) => panic!("{detail:?} {body} was read as {transcript:?}"),
                Err(error) => error,
            };
            assert_eq!(
                error.kind(),
                ErrorKind::InvalidResponse,
                "{detail:?} {body}"
            );
            assert_eq!(error.status(), Some(200));
            assert!(!error.to_string().contains("private-words"), "{error}");
        }
    }
}

/// Both granularities are asked for either way: the answer has segments
/// beside the words, and the gateway leaves out what the client did not ask
/// for.
#[tokio::test]
async fn words_with_or_without_segments_send_the_same_request() {
    let body = json!({ "text": "hello", "words": [], "segments": [] });
    let mut sent = Vec::new();
    for detail in [SttDetail::Words, SttDetail::WordsAndSegments] {
        let server = replay(&json_answer(200, &body)).await;

        provider(&server).transcribe(request(detail)).await.unwrap();

        sent.push(server.last_request().unwrap().fields());
    }

    assert_eq!(sent[0], sent[1]);
    assert!(sent[0].contains(&("timestamp_granularities[]".into(), "segment".into())));
}

#[tokio::test]
async fn text_detail_drops_a_negative_duration_and_keeps_the_transcript() {
    for duration in [json!(-1.5), json!("-2"), json!(-0.001)] {
        let body = json!({ "text": "hello", "language": "english", "duration": duration });
        let server = replay(&json_answer(200, &body)).await;

        let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

        assert_eq!(transcript.text, "hello", "{duration}");
        assert_eq!(transcript.language.as_deref(), Some("english"));
        assert_eq!(transcript.duration_seconds, None, "{duration}");
    }
}

#[tokio::test]
async fn a_negative_duration_is_an_invalid_response_when_timings_were_asked_for() {
    for detail in [SttDetail::Segments, SttDetail::Words] {
        for duration in [json!(-1.5), json!("-2"), json!(-0.001)] {
            let body = json!({ "text": "private-words", "duration": duration });
            let server = replay(&json_answer(200, &body)).await;

            let error = provider(&server)
                .transcribe(request(detail))
                .await
                .unwrap_err();

            assert_eq!(
                error.kind(),
                ErrorKind::InvalidResponse,
                "{detail:?} {duration}"
            );
            assert_eq!(error.status(), Some(200));
            assert!(!error.to_string().contains("private-words"), "{error}");
        }
    }
}

#[tokio::test]
async fn a_duration_of_zero_is_still_read() {
    for detail in DETAILS {
        let body = json!({ "text": "hello", "duration": 0 });
        let server = replay(&json_answer(200, &body)).await;

        let transcript = provider(&server).transcribe(request(detail)).await.unwrap();

        assert_eq!(transcript.duration_seconds, Some(0.0), "{detail:?}");
    }
}
