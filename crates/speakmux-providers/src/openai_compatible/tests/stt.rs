//! Transcription: the request the adapter sends and the answer it reads.

use bytes::Bytes;
use serde_json::json;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, Segment, SttDetail, SttProvider, SttRequest, Tokens, Word,
};
use speakmux_core::testkit::{replay, test_context};

use super::super::{OpenAiCompatible, VendorOptions};
use super::{WAV, answer, holds, json_answer, pairs, provider, provider_with, stt_request};

#[tokio::test]
async fn text_detail_sends_the_file_the_model_and_the_json_format() {
    let server = replay(&json_answer(200, &json!({ "text": "hello there" }))).await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/audio/transcriptions");
    assert_eq!(seen.query, None);
    assert!(seen.header_names.contains(&"authorization".to_owned()));
    assert_eq!(
        seen.fields(),
        pairs(&[("model", "whisper-test"), ("response_format", "json")])
    );
    let file = b"name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n";
    assert!(holds(&seen.body, file), "{seen:?}");
    assert!(holds(&seen.body, WAV));
    assert_eq!(transcript.text, "hello there");
    assert_eq!(transcript.language, None);
    assert_eq!(transcript.duration_seconds, None);
    assert!(transcript.segments.is_empty());
    assert!(transcript.words.is_empty());
    assert_eq!(transcript.confidence, None);
}

#[tokio::test]
async fn the_file_part_is_named_after_the_clip_format() {
    let server = replay(&json_answer(200, &json!({ "text": "hello" }))).await;
    let request = SttRequest {
        audio: AudioInput {
            bytes: Bytes::from_static(b"ID3"),
            format: AudioFormat::Mp3,
        },
        ..stt_request()
    };

    provider(&server).transcribe(request).await.unwrap();

    let seen = server.last_request().unwrap();
    let file = b"name=\"file\"; filename=\"audio.mp3\"\r\nContent-Type: audio/mpeg\r\n";
    assert!(holds(&seen.body, file), "{seen:?}");
}

#[tokio::test]
async fn the_language_and_the_prompt_are_sent_when_set() {
    let server = replay(&json_answer(200, &json!({ "text": "hello there" }))).await;
    let request = SttRequest {
        language: Some("en".into()),
        prompt: Some("A short greeting.".into()),
        ..stt_request()
    };

    provider(&server).transcribe(request).await.unwrap();

    let mut fields = server.last_request().unwrap().fields();
    fields.sort();
    assert_eq!(
        fields,
        pairs(&[
            ("language", "en"),
            ("model", "whisper-test"),
            ("prompt", "A short greeting."),
            ("response_format", "json"),
        ])
    );
}

#[tokio::test]
async fn segments_detail_asks_for_verbose_json_and_reads_the_segments() {
    let body = json!({
        "task": "transcribe",
        "text": "hello there",
        "language": "english",
        "duration": 1.5,
        "segments": [
            { "id": 0, "start": 0.0, "end": 0.7, "text": "hello", "avg_logprob": -0.2 },
            { "id": 1, "start": 0.7, "end": 1.5, "text": " there", "avg_logprob": -0.3 },
        ],
    });
    let server = replay(&json_answer(200, &body)).await;
    let request = SttRequest {
        detail: SttDetail::Segments,
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    assert_eq!(
        server.last_request().unwrap().fields(),
        pairs(&[
            ("model", "whisper-test"),
            ("response_format", "verbose_json")
        ])
    );
    assert_eq!(transcript.text, "hello there");
    assert_eq!(transcript.language.as_deref(), Some("english"));
    assert_eq!(transcript.duration_seconds, Some(1.5));
    assert_eq!(
        transcript.segments,
        [
            Segment {
                start: 0.0,
                end: 0.7,
                text: "hello".into(),
                avg_logprob: Some(-0.2),
                ..Segment::default()
            },
            Segment {
                start: 0.7,
                end: 1.5,
                text: " there".into(),
                avg_logprob: Some(-0.3),
                ..Segment::default()
            },
        ]
    );
    assert!(transcript.words.is_empty());
}

/// The optional fields of a segment are kept as the provider sent them, are
/// absent when it sent none, and one in an unexpected shape is left out
/// without costing the segment.
#[tokio::test]
async fn the_optional_fields_of_a_segment_are_kept_or_left_out() {
    let body = json!({
        "text": "hello there",
        "segments": [
            {
                "start": 0.0, "end": 0.7, "text": "hello", "seek": 3, "tokens": [1, 2],
                "temperature": 0.2, "avg_logprob": -0.5, "compression_ratio": 1.25,
                "no_speech_prob": 0.01,
            },
            { "start": 0.7, "end": 1.5, "text": " there" },
            {
                "start": 1.5, "end": 2.0, "text": "!", "seek": "zero", "tokens": "none",
                "temperature": null, "avg_logprob": [], "compression_ratio": {},
                "no_speech_prob": "low",
            },
        ],
    });
    let server = replay(&json_answer(200, &body)).await;
    let request = SttRequest {
        detail: SttDetail::Segments,
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    let segments = &transcript.segments;
    assert_eq!(
        segments[0],
        Segment {
            start: 0.0,
            end: 0.7,
            text: "hello".into(),
            seek: Some(3),
            tokens: Some(vec![1, 2]),
            temperature: Some(0.2),
            avg_logprob: Some(-0.5),
            compression_ratio: Some(1.25),
            no_speech_prob: Some(0.01),
        }
    );
    for (place, text) in [(1, " there"), (2, "!")] {
        let expected = Segment {
            start: segments[place].start,
            end: segments[place].end,
            text: text.into(),
            ..Segment::default()
        };
        assert_eq!(segments[place], expected);
    }
}

#[tokio::test]
async fn words_detail_asks_for_both_granularities_and_reads_the_words() {
    let body = json!({
        "text": "hello there",
        "language": "english",
        "duration": 1.5,
        "words": [
            { "word": "hello", "start": 0.0, "end": 0.7 },
            { "word": "there", "start": 0.7, "end": 1.5 },
        ],
        "segments": [{ "start": 0.0, "end": 1.5, "text": "hello there" }],
    });
    let server = replay(&json_answer(200, &body)).await;
    let request = SttRequest {
        detail: SttDetail::Words,
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    assert_eq!(
        server.last_request().unwrap().fields(),
        pairs(&[
            ("model", "whisper-test"),
            ("response_format", "verbose_json"),
            ("timestamp_granularities[]", "word"),
            ("timestamp_granularities[]", "segment"),
        ])
    );
    assert_eq!(
        transcript.words,
        [
            Word {
                start: 0.0,
                end: 0.7,
                word: "hello".into()
            },
            Word {
                start: 0.7,
                end: 1.5,
                word: "there".into()
            },
        ]
    );
    assert_eq!(transcript.segments.len(), 1);
    assert_eq!(transcript.duration_seconds, Some(1.5));
}

#[tokio::test]
async fn null_optional_parts_of_an_answer_are_read_as_absent() {
    let body = json!({
        "text": "hello",
        "language": null,
        "duration": null,
        "segments": null,
        "words": null,
    });
    let server = replay(&json_answer(200, &body)).await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    assert_eq!(transcript.text, "hello");
    assert_eq!(transcript.language, None);
    assert_eq!(transcript.duration_seconds, None);
    assert!(transcript.segments.is_empty());
    assert!(transcript.words.is_empty());
}

#[tokio::test]
async fn a_success_without_text_is_an_invalid_response_that_hides_the_body() {
    let bodies = [
        json!({ "transcript": "private-words" }).to_string(),
        json!({ "text": 7, "note": "private-words" }).to_string(),
        "<html>private-words</html>".to_owned(),
        String::new(),
    ];
    for body in bodies {
        let server = replay(&answer(200, &[], body.as_bytes())).await;

        let error = provider(&server)
            .transcribe(stt_request())
            .await
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::InvalidResponse, "{body}");
        assert_eq!(error.status(), Some(200));
        assert!(!error.is_retryable());
        assert!(!error.to_string().contains("private-words"), "{error}");
    }
}

#[tokio::test]
async fn the_base_url_may_end_with_a_slash_or_not() {
    for base in ["v1", "v1/"] {
        let server = replay(&json_answer(200, &json!({ "text": "hello" }))).await;
        let base_url = server.url().join(&format!("/{base}")).unwrap();
        let provider = OpenAiCompatible::new(base_url, test_context(), VendorOptions::default());

        provider.transcribe(stt_request()).await.unwrap();

        let seen = server.last_request().unwrap();
        assert_eq!(seen.path, "/v1/audio/transcriptions", "{base}");
    }
}

#[tokio::test]
async fn a_query_on_the_base_url_is_kept() {
    let server = replay(&json_answer(200, &json!({ "text": "hello" }))).await;
    let mut base_url = server.url();
    base_url.set_query(Some("api-version=2"));
    let provider = OpenAiCompatible::new(base_url, test_context(), VendorOptions::default());

    provider.transcribe(stt_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.path, "/v1/audio/transcriptions");
    assert_eq!(seen.query.as_deref(), Some("api-version=2"));
}

#[tokio::test]
async fn text_detail_ignores_the_parts_of_an_answer_it_cannot_read() {
    let bodies = [
        json!({ "text": "hello", "duration": "soon" }),
        json!({ "text": "hello", "duration": [1.5] }),
        json!({ "text": "hello", "language": 7 }),
        json!({ "text": "hello", "segments": [{ "start": "x", "end": 1.0, "text": "hello" }] }),
        json!({ "text": "hello", "segments": "none" }),
        json!({ "text": "hello", "words": [{ "word": "hello", "start": 0.0 }] }),
        json!({ "text": "hello", "words": { "count": 1 } }),
    ];
    for body in bodies {
        let server = replay(&json_answer(200, &body)).await;

        let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

        assert_eq!(transcript.text, "hello", "{body}");
        assert_eq!(transcript.language, None, "{body}");
        assert_eq!(transcript.duration_seconds, None, "{body}");
        assert!(transcript.segments.is_empty(), "{body}");
        assert!(transcript.words.is_empty(), "{body}");
    }
}

#[tokio::test]
async fn text_detail_keeps_the_parts_it_can_read_beside_one_it_cannot() {
    let body = json!({
        "text": "hello",
        "language": "english",
        "duration": 1.5,
        "segments": [{ "start": 0.0, "end": 1.5, "text": "hello" }],
        "words": "none",
    });
    let server = replay(&json_answer(200, &body)).await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    assert_eq!(transcript.language.as_deref(), Some("english"));
    assert_eq!(transcript.duration_seconds, Some(1.5));
    assert_eq!(transcript.segments.len(), 1);
    assert!(transcript.words.is_empty());
}

#[tokio::test]
async fn a_duration_given_as_a_numeric_string_is_read_in_every_mode() {
    for detail in [SttDetail::Text, SttDetail::Segments, SttDetail::Words] {
        for (duration, seconds) in [("1.5", 1.5), (" 12 ", 12.0), ("0", 0.0)] {
            let body = json!({ "text": "hello", "duration": duration });
            let server = replay(&json_answer(200, &body)).await;
            let request = SttRequest {
                detail,
                ..stt_request()
            };

            let transcript = provider(&server).transcribe(request).await.unwrap();

            assert_eq!(transcript.text, "hello");
            assert_eq!(
                transcript.duration_seconds,
                Some(seconds),
                "{detail:?} {duration:?}"
            );
        }
    }
}

#[tokio::test]
async fn timings_that_were_asked_for_and_cannot_be_read_are_an_invalid_response() {
    let bodies = [
        json!({ "text": "private-words", "segments": [{ "start": 0.0, "text": "hello" }] }),
        json!({ "text": "private-words", "segments": "none" }),
        json!({ "text": "private-words", "words": [{ "word": "hello", "start": "x", "end": 1 }] }),
        json!({ "text": "private-words", "words": { "count": 1 } }),
        json!({ "text": "private-words", "duration": "soon" }),
        json!({ "text": "private-words", "duration": "NaN" }),
        json!({ "text": "private-words", "duration": "inf" }),
    ];
    for detail in [SttDetail::Segments, SttDetail::Words] {
        for body in &bodies {
            let server = replay(&json_answer(200, body)).await;
            let request = SttRequest {
                detail,
                ..stt_request()
            };

            let error = provider(&server).transcribe(request).await.unwrap_err();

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

#[tokio::test]
async fn a_vendor_that_takes_a_list_gets_the_language_as_languages() {
    let server = replay(&json_answer(200, &json!({ "text": "hello there" }))).await;
    let options = VendorOptions {
        language_as_list: true,
        ..VendorOptions::default()
    };
    let request = SttRequest {
        language: Some("hi".into()),
        ..stt_request()
    };

    provider_with(&server, options)
        .transcribe(request)
        .await
        .unwrap();

    let mut fields = server.last_request().unwrap().fields();
    fields.sort();
    assert_eq!(
        fields,
        pairs(&[
            ("languages[]", "hi"),
            ("model", "whisper-test"),
            ("response_format", "json"),
        ])
    );
}

#[tokio::test]
async fn the_first_language_found_is_the_transcripts_language() {
    let cases = [
        (json!([{ "code": "fr" }, { "code": "en" }]), Some("fr")),
        (json!([{ "code": " hi " }]), Some("hi")),
        (json!([]), None),
        (json!([{ "code": "" }]), None),
        (json!([{ "name": "French" }]), None),
        (json!("fr"), None),
        (json!(null), None),
    ];
    for (languages, expected) in cases {
        let body = json!({ "text": "Bonjour", "languages": languages });
        let server = replay(&json_answer(200, &body)).await;

        let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

        assert_eq!(transcript.language.as_deref(), expected, "{languages}");
    }
}

#[tokio::test]
async fn a_language_field_comes_before_the_languages_found() {
    let body = json!({ "text": "Bonjour", "language": "french",
                       "languages": [{ "code": "fr" }] });
    let server = replay(&json_answer(200, &body)).await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    assert_eq!(transcript.language.as_deref(), Some("french"));
}

#[tokio::test]
async fn usage_in_tokens_gives_the_tokens_billed() {
    let detailed = json!({ "type": "tokens", "input_tokens": 14, "output_tokens": 45,
                           "total_tokens": 59,
                           "input_token_details": { "text_tokens": 4, "audio_tokens": 10 } });
    let plain = json!({ "type": "tokens", "input_tokens": 14, "output_tokens": 45,
                        "total_tokens": 59 });
    let cases = [
        (
            detailed,
            Tokens {
                audio_in: 10,
                text_in: 4,
                audio_out: 0,
                text_out: 45,
            },
        ),
        (
            plain,
            Tokens {
                audio_in: 14,
                text_in: 0,
                audio_out: 0,
                text_out: 45,
            },
        ),
    ];
    for (usage, expected) in cases {
        let body = json!({ "text": "hello", "usage": usage });
        let server = replay(&json_answer(200, &body)).await;

        let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

        assert_eq!(transcript.tokens, Some(expected), "{usage}");
        assert_eq!(transcript.duration_seconds, None);
    }
}

#[tokio::test]
async fn usage_in_seconds_is_the_duration_when_the_answer_gives_none() {
    let usage = json!({ "type": "duration", "seconds": 7 });
    let server = replay(&json_answer(
        200,
        &json!({ "text": "hello", "usage": usage }),
    ))
    .await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    assert_eq!(transcript.duration_seconds, Some(7.0));
    assert_eq!(transcript.tokens, None);

    let both = json!({ "text": "hello", "duration": 6.5, "usage": usage });
    let server = replay(&json_answer(200, &both)).await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    assert_eq!(transcript.duration_seconds, Some(6.5));
}

#[tokio::test]
async fn usage_in_another_shape_costs_nothing() {
    let shapes = [
        json!({ "type": "tokens", "input_tokens": "many" }),
        json!({ "type": "duration", "seconds": -1 }),
        json!({ "type": "minutes", "minutes": 1 }),
        json!("free"),
    ];
    for detail in [SttDetail::Text, SttDetail::Segments] {
        for usage in &shapes {
            let body = json!({ "text": "hello", "segments": [], "usage": usage });
            let server = replay(&json_answer(200, &body)).await;
            let request = SttRequest {
                detail,
                ..stt_request()
            };

            let transcript = provider(&server).transcribe(request).await.unwrap();

            assert_eq!(transcript.text, "hello", "{detail:?} {usage}");
            assert_eq!(transcript.tokens, None);
            assert_eq!(transcript.duration_seconds, None);
        }
    }
}
