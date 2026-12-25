//! The text of a clip as events, against hand-written answers in the shapes
//! of OpenAI's reference.

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    ErrorKind, ProviderError, SttDetail, SttProvider, SttRequest, Tokens, Transcript,
    TranscriptPart, TranscriptStream,
};
use speakmux_core::testkit::{Recording, replay};

use super::{json_answer, plain, provider};

fn events(events: &[Value]) -> Recording {
    let body: String = events
        .iter()
        .map(|event| {
            format!(
                "event: {}\ndata: {event}\n\n",
                event["type"].as_str().unwrap()
            )
        })
        .collect();
    Recording {
        name: "handwritten".into(),
        status: 200,
        headers: vec![("content-type".to_owned(), "text/event-stream".to_owned())],
        body: Bytes::from(body),
        note: None,
    }
}

fn delta(text: &str) -> Value {
    json!({ "type": "transcript.text.delta", "delta": text, "logprobs": [] })
}

/// Every text until the end, and how it ended.
async fn all(mut stream: TranscriptStream) -> (Vec<String>, Result<Transcript, ProviderError>) {
    let mut texts = Vec::new();
    loop {
        match stream.source.next().await {
            Ok(TranscriptPart::Text(text)) => texts.push(text),
            Ok(TranscriptPart::Complete(transcript)) => return (texts, Ok(transcript)),
            Err(error) => return (texts, Err(error)),
        }
    }
}

#[tokio::test]
async fn the_text_comes_in_pieces_and_then_whole() {
    let done = json!({
        "type": "transcript.text.done",
        "text": "What is the weather?",
        "languages": [{ "code": "en" }],
        "usage": {
            "type": "tokens", "input_tokens": 40, "output_tokens": 6, "total_tokens": 46,
            "input_token_details": { "audio_tokens": 38, "text_tokens": 2 },
        },
    });
    let answer = events(&[
        json!({ "type": "transcript.new.kind" }),
        delta("What is"),
        delta(" the weather?"),
        done,
    ]);
    let server = replay(&answer).await;

    let stream = provider(&server).transcribe_stream(plain()).await.unwrap();

    assert!(stream.as_made);
    let (texts, end) = all(stream).await;
    assert_eq!(texts, ["What is", " the weather?"]);
    let transcript = end.unwrap();
    assert_eq!(transcript.text, "What is the weather?");
    assert_eq!(transcript.language.as_deref(), Some("en"));
    let tokens = Tokens {
        audio_in: 38,
        text_in: 2,
        audio_out: 0,
        text_out: 6,
    };
    assert_eq!(transcript.tokens, Some(tokens));
    let fields = server.last_request().unwrap().fields();
    assert!(fields.contains(&("stream".to_owned(), "true".to_owned())));
    assert!(fields.contains(&("response_format".to_owned(), "json".to_owned())));
}

#[tokio::test]
async fn an_answer_that_is_no_event_stream_is_read_whole() {
    let server = replay(&json_answer(200, &json!({ "text": "hello" }))).await;

    let stream = provider(&server).transcribe_stream(plain()).await.unwrap();

    assert!(!stream.as_made);
    let (texts, end) = all(stream).await;
    assert_eq!(texts, ["hello"]);
    assert_eq!(end.unwrap().text, "hello");
}

#[tokio::test]
async fn a_transcript_that_breaks_off_is_an_error() {
    let error = json!({ "type": "error", "error": {
        "type": "requests", "code": "rate_limit_exceeded", "message": "slow down" } });
    let cases = [
        (vec![delta("What"), error], ErrorKind::Quota),
        (vec![delta("What")], ErrorKind::Upstream),
        (
            vec![delta("What"), json!({ "type": "transcript.text.done" })],
            ErrorKind::InvalidResponse,
        ),
        (
            vec![
                delta("What"),
                json!({ "type": "transcript.text.delta", "delta": 7 }),
            ],
            ErrorKind::InvalidResponse,
        ),
    ];
    for (answer, kind) in cases {
        let server = replay(&events(&answer)).await;
        let stream = provider(&server).transcribe_stream(plain()).await.unwrap();
        let (texts, end) = all(stream).await;
        assert_eq!(texts, ["What"]);
        assert_eq!(end.unwrap_err().kind(), kind);
    }
}

#[tokio::test]
async fn a_refusal_comes_before_the_stream() {
    let body = json!({ "error": { "message": "no", "code": "invalid_api_key" } });
    let server = replay(&json_answer(401, &body)).await;
    let error = provider(&server)
        .transcribe_stream(plain())
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Auth);

    let timed = SttRequest {
        detail: SttDetail::Words,
        ..plain()
    };
    let error = provider(&server)
        .transcribe_stream(timed)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
}
