//! Answers to a transcription that the adapter reads, and those it refuses.

use std::borrow::Cow;

use serde_json::{Value, json};
use speakmux_core::speech::{
    ErrorKind, SttDetail, SttProvider, SttRequest, Tokens, Transcript, Word,
};
use speakmux_core::testkit::replay;

use super::super::interaction::{Way, outputs};
use super::{answer, interaction, json_answer, provider, stt_request, transcribed};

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
            assert!(!error.message().contains("Hello"), "{error}");
            error.kind()
        })
}

/// [`transcribed`] with its status set to `status`.
fn with_status(status: &Value) -> Value {
    let mut body = transcribed();
    body["status"] = status.clone();
    body
}

/// An answer whose one word has `start_offset` set to `offset`.
fn word_starting_at(offset: &Value) -> Value {
    interaction(&json!([{
        "type": "text",
        "text": "Hello",
        "annotations": [{ "type": "word_info", "text": "Hello",
                          "start_offset": offset, "end_offset": "0.5s" }],
    }]))
}

#[tokio::test]
async fn an_interaction_that_did_not_complete_is_an_upstream_error() {
    let unfinished = [
        "failed",
        "cancelled",
        "incomplete",
        "in_progress",
        "requires_action",
        "requires_continuation",
    ];
    for status in unfinished {
        let kind = read(&with_status(&json!(status)), SttDetail::Text)
            .await
            .unwrap_err();
        assert_eq!(kind, ErrorKind::Upstream, "{status}");
    }
}

#[tokio::test]
async fn an_answer_without_a_status_or_that_is_no_interaction_is_an_invalid_response() {
    let mut no_status = transcribed();
    no_status.as_object_mut().unwrap().remove("status");
    let unreadable = [
        no_status,
        with_status(&json!(null)),
        with_status(&json!(1)),
        json!([]),
        json!({ "status": "completed", "steps": [{ "content": [] }] }),
        json!({ "status": "completed", "steps": "none" }),
    ];
    for body in unreadable {
        let kind = read(&body, SttDetail::Text).await.unwrap_err();
        assert_eq!(kind, ErrorKind::InvalidResponse, "{body}");
    }
}

#[tokio::test]
async fn an_answer_with_no_text_is_an_invalid_response_never_an_empty_transcript() {
    let no_output = json!({ "status": "completed", "steps": [] });
    let no_steps = json!({ "status": "completed" });
    let audio_only = interaction(&json!([{ "type": "audio", "data": "AAAA" }]));
    let text_without_text = interaction(&json!([{ "type": "text" }]));
    let only_input = json!({ "status": "completed", "steps": [
        { "type": "user_input", "content": [{ "type": "text", "text": "Hello" }] },
    ] });
    for body in [
        no_output,
        no_steps,
        audio_only,
        text_without_text,
        only_input,
    ] {
        let kind = read(&body, SttDetail::Text).await.unwrap_err();
        assert_eq!(kind, ErrorKind::InvalidResponse, "{body}");
    }
}

#[tokio::test]
async fn an_answer_that_is_not_json_is_an_invalid_response() {
    let server = replay(&answer(200, &[("content-type", "text/plain")], b"Hello")).await;

    let error = provider(&server)
        .transcribe(stt_request())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
    assert!(!error.message().contains("Hello"), "{error}");
}

#[tokio::test]
async fn silence_is_a_success_with_empty_text() {
    let silence = interaction(&json!([{ "type": "text", "text": "" }]));

    let transcript = read(&silence, SttDetail::Text).await.unwrap();

    assert_eq!(transcript.text, "");
}

#[tokio::test]
async fn the_text_parts_of_every_model_output_are_joined_in_order() {
    let body = json!({ "status": "completed", "steps": [
        { "type": "model_output", "content": [
            { "type": "text", "text": "Hello " },
            { "type": "thought", "text": "ignored" },
        ] },
        { "type": "user_input", "content": [{ "type": "text", "text": "ignored" }] },
        { "type": "model_output", "content": [{ "type": "text", "text": "world" }] },
    ] });

    let transcript = read(&body, SttDetail::Text).await.unwrap();

    assert_eq!(transcript.text, "Hello world");
}

#[tokio::test]
async fn offsets_are_read_from_the_seconds_form() {
    for (offset, seconds) in [("0s", 0.0), ("1.25s", 1.25), ("12s", 12.0), ("0.100s", 0.1)] {
        let transcript = read(&word_starting_at(&json!(offset)), SttDetail::Words)
            .await
            .unwrap();

        let expected = Word {
            word: "Hello".into(),
            start: seconds,
            end: 0.5,
        };
        assert_eq!(transcript.words, [expected], "{offset}");
    }
}

#[tokio::test]
async fn a_malformed_word_timing_is_an_invalid_response_when_words_were_asked_for() {
    let malformed = [
        json!("0.1"),
        json!(0.1),
        json!("-1s"),
        json!("s"),
        json!("NaNs"),
        json!("infs"),
        json!("0.1ms"),
        json!(null),
    ];
    for offset in malformed {
        let body = word_starting_at(&offset);

        let kind = read(&body, SttDetail::Words).await.unwrap_err();
        assert_eq!(kind, ErrorKind::InvalidResponse, "{offset}");

        let text = read(&body, SttDetail::Text).await.unwrap();
        assert_eq!(text.text, "Hello", "{offset}");
        assert!(text.words.is_empty());
    }
}

#[tokio::test]
async fn a_word_timing_without_its_word_is_an_invalid_response() {
    let body = interaction(&json!([{
        "type": "text",
        "text": "Hello",
        "annotations": [{ "type": "word_info", "start_offset": "0s", "end_offset": "1s" }],
    }]));

    let kind = read(&body, SttDetail::Words).await.unwrap_err();

    assert_eq!(kind, ErrorKind::InvalidResponse);
}

#[tokio::test]
async fn annotations_of_other_types_are_left_out_of_the_words() {
    let body = interaction(&json!([{
        "type": "text",
        "text": "Hello",
        "annotations": [
            { "type": "url_citation", "url": "https://example.com" },
            { "type": "word_info", "text": "Hello", "start_offset": "0s", "end_offset": "1s" },
        ],
    }]));

    let transcript = read(&body, SttDetail::Words).await.unwrap();

    assert_eq!(transcript.words.len(), 1);
}

/// The base64 of a speech answer and the text of a transcription are read
/// in place, not copied, when they hold no JSON escape; a string that holds
/// one is copied to be unescaped.
#[test]
fn strings_without_escapes_are_borrowed_from_the_answer() {
    let body = interaction(&json!([
        { "type": "audio", "data": "UklGRg==", "mime_type": "audio/wav" },
        { "type": "text", "text": "Hello" },
        { "type": "text", "text": "line\nbreak" },
    ]))
    .to_string();

    let parts = outputs(200, body.as_bytes(), Way::Speech).unwrap().parts;

    let data = &parts[0].data.as_ref().unwrap().0;
    assert!(matches!(data, Cow::Borrowed("UklGRg==")), "{data:?}");
    let text = &parts[1].text.as_ref().unwrap().0;
    assert!(matches!(text, Cow::Borrowed("Hello")), "{text:?}");
    let escaped = &parts[2].text.as_ref().unwrap().0;
    assert!(
        matches!(escaped, Cow::Owned(text) if text == "line\nbreak"),
        "{escaped:?}"
    );
}

/// The tokens of `usage` are read by modality: audio read for a
/// transcription, audio written for speech, as Google's recorded answers of
/// 2026-12-20 give them.
#[test]
fn the_usage_gives_the_tokens_by_modality() {
    let mut body = interaction(&json!([{ "type": "text", "text": "Hello" }]));
    body["usage"] = json!({
        "total_tokens": 118,
        "total_input_tokens": 110,
        "input_tokens_by_modality": [
            { "modality": "audio", "tokens": 109 },
            { "modality": "text", "tokens": 1 },
        ],
        "total_output_tokens": 8,
        "total_thought_tokens": 2,
    });
    let text = body.to_string();

    let read = outputs(200, text.as_bytes(), Way::Transcription).unwrap();

    assert_eq!(
        read.tokens,
        Some(Tokens {
            audio_in: 109,
            text_in: 1,
            audio_out: 0,
            text_out: 10,
        })
    );
}

/// Without a list by modality, a total counts as what the request reads or
/// writes: text read and audio written for speech.
#[test]
fn a_total_without_modalities_counts_as_the_ways_own() {
    let mut body = interaction(&json!([{ "type": "text", "text": "Hello" }]));
    body["usage"] = json!({ "total_input_tokens": 6, "total_output_tokens": 29 });
    let text = body.to_string();

    let speech = outputs(200, text.as_bytes(), Way::Speech).unwrap();
    assert_eq!(
        speech.tokens,
        Some(Tokens {
            text_in: 6,
            audio_out: 29,
            ..Tokens::default()
        })
    );
    let heard = outputs(200, text.as_bytes(), Way::Transcription).unwrap();
    assert_eq!(
        heard.tokens,
        Some(Tokens {
            audio_in: 6,
            text_out: 29,
            ..Tokens::default()
        })
    );
}

/// An answer without `usage` has no tokens, and a transcript then has none.
#[tokio::test]
async fn an_answer_without_usage_has_no_tokens() {
    let body = interaction(&json!([{ "type": "text", "text": "Hello" }]));
    let text = body.to_string();
    assert_eq!(
        outputs(200, text.as_bytes(), Way::Transcription)
            .unwrap()
            .tokens,
        None
    );
    let transcript = read(&body, SttDetail::Text).await.unwrap();
    assert_eq!(transcript.tokens, None);
}

/// The answers recorded on 2026-12-20 carry their `usage`, which is read as
/// Google counted it.
#[test]
fn the_recorded_answers_give_their_tokens() {
    let heard = include_bytes!("../recordings/stt_language_hint.body");
    let read = outputs(200, heard, Way::Transcription).unwrap();
    assert_eq!(
        read.tokens,
        Some(Tokens {
            audio_in: 109,
            text_in: 1,
            audio_out: 0,
            text_out: 8,
        })
    );
    let spoken = include_bytes!("../recordings/tts_format_wav.body");
    let read = outputs(200, spoken, Way::Speech).unwrap();
    assert_eq!(
        read.tokens,
        Some(Tokens {
            audio_in: 0,
            text_in: 6,
            audio_out: 29,
            text_out: 0,
        })
    );
}
