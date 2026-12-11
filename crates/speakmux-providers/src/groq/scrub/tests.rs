//! What [`fit_to_save`] cleans, keeps and refuses.

use bytes::Bytes;
use speakmux_core::testkit::Recording;

use super::wav::tests::{STREAMED, wav};
use super::{EDITED_NOTE, Refusal, fit_to_save};

fn answer(content_type: &str, body: &[u8]) -> Recording {
    Recording {
        name: "answer".to_owned(),
        status: 200,
        headers: vec![("content-type".to_owned(), content_type.to_owned())],
        body: Bytes::copy_from_slice(body),
        note: None,
    }
}

fn json_answer(body: &str) -> Recording {
    answer("application/json", body.as_bytes())
}

fn refusal_of(body: &str) -> Refusal {
    fit_to_save(json_answer(body)).unwrap_err()
}

#[test]
fn the_request_id_is_replaced_with_zeros_and_the_note_says_so() {
    let captured = json_answer(r#"{"text":" Hi.","x_groq":{"id":"req_01abcXYZ789"}}"#);

    let fit = fit_to_save(captured).unwrap();

    assert_eq!(
        fit.body.as_ref(),
        br#"{"text":" Hi.","x_groq":{"id":"req_00000000000"}}"#
    );
    assert_eq!(fit.note.as_deref(), Some(EDITED_NOTE));
    assert_eq!(fit.name, "answer");
    assert_eq!(fit.status, 200);
}

#[test]
fn only_the_id_changes_and_every_other_byte_is_kept() {
    let captured = json_answer(
        "{ \"duration\": 12.629312512,\n  \"x_groq\": { \"region\": \"west1\", \"id\": \
         \"req_a1-B2\" },\n  \"text\": \"caf\u{e9} \\u0041\", \"id\": \"top\" }",
    );

    let fit = fit_to_save(captured).unwrap();

    assert_eq!(
        String::from_utf8_lossy(&fit.body),
        "{ \"duration\": 12.629312512,\n  \"x_groq\": { \"region\": \"west1\", \"id\": \
         \"req_00000\" },\n  \"text\": \"caf\u{e9} \\u0041\", \"id\": \"top\" }"
    );
}

#[test]
fn an_id_that_does_not_start_as_expected_is_replaced_whole() {
    let fit = fit_to_save(json_answer(r#"{"x_groq":{"id":"01abc-d"}}"#)).unwrap();

    assert_eq!(fit.body.as_ref(), br#"{"x_groq":{"id":"0000000"}}"#);
    assert_eq!(fit.note.as_deref(), Some(EDITED_NOTE));
}

#[test]
fn the_id_is_found_whatever_the_case_of_the_content_type() {
    let captured = Recording {
        headers: vec![(
            "Content-Type".to_owned(),
            "Application/JSON; charset=utf-8".to_owned(),
        )],
        ..json_answer(r#"{"x_groq":{"id":"req_abc"}}"#)
    };

    let fit = fit_to_save(captured).unwrap();

    assert_eq!(fit.body.as_ref(), br#"{"x_groq":{"id":"req_000"}}"#);
}

#[test]
fn a_json_body_under_another_content_type_is_cleaned_too() {
    let captured = answer("text/plain", br#"{"x_groq":{"id":"abc"}}"#);

    let fit = fit_to_save(captured).unwrap();

    assert_eq!(fit.body.as_ref(), br#"{"x_groq":{"id":"000"}}"#);
}

#[test]
fn an_answer_without_a_request_id_is_kept_as_it_is() {
    for body in [
        r#"{"error":{"message":"Invalid API Key"}}"#,
        r#"{"text":" Hi.","x_groq":{}}"#,
        r#"{"text":" Hi.","x_groq":"none"}"#,
        r#"["a1","b2c"]"#,
        r#"{"text":" The request was sent."}"#,
    ] {
        let captured = json_answer(body);

        assert_eq!(fit_to_save(captured.clone()), Ok(captured), "{body}");
    }
}

/// A WAV answer as Groq sends one: sizes that say the length is not known,
/// an encoder tag, and then `samples`.
fn wav_answer(tag: &[u8], samples: &[u8]) -> Recording {
    let chunks: [(&[u8; 4], &[u8]); 3] = [
        (
            b"fmt ",
            &[1, 0, 1, 0, 0xc0, 0x5d, 0, 0, 0x80, 0xbb, 0, 0, 2, 0, 16, 0],
        ),
        (b"LIST", tag),
        (b"data", samples),
    ];
    answer("audio/wav", &wav(&chunks, STREAMED))
}

#[test]
fn audio_is_kept_as_it_is() {
    let audio = wav_answer(
        b"INFOISFT\x0d\x00\x00\x00Lavf61.7.100\x00\x00",
        &[0, 1, 2, 3],
    );

    assert_eq!(fit_to_save(audio.clone()), Ok(audio));
}

#[test]
fn the_samples_of_a_wav_answer_are_not_read_as_text() {
    let samples = b"\x00req_9z9\xff org_9z9 {\"x_groq\":{\"id\":\"req_9z9\"}}";
    let audio = wav_answer(b"INFO", samples);

    assert_eq!(fit_to_save(audio.clone()), Ok(audio));
}

#[test]
fn a_wav_answer_whose_other_chunks_hold_an_id_is_refused() {
    let request = wav_answer(b"INFOICMT\x0a\x00\x00\x00req_01abc\x00", &[0, 1]);
    let organisation = wav_answer(b"INFOICMT\x0a\x00\x00\x00org_01abc\x00", &[0, 1]);

    assert_eq!(fit_to_save(request), Err(Refusal::RequestIdRemains));
    assert_eq!(fit_to_save(organisation), Err(Refusal::NamesAnOrganisation));
}

#[test]
fn an_answer_that_says_wav_and_is_not_is_refused() {
    let whole = wav(&[(b"fmt ", &[0; 16]), (b"data", &[0, 1])], STREAMED);
    for body in [
        b"".as_slice(),
        b"an error page, not audio",
        br#"{"error":{"message":"no"}}"#,
        b"RIFF\x24\x00\x00\x00WAVEfmt \x00\xff{",
        &whole[..whole.len() - 10],
    ] {
        for content_type in ["audio/wav", "Audio/X-WAV; rate=24000", " audio/wave"] {
            let said = answer(content_type, body);

            assert_eq!(fit_to_save(said), Err(Refusal::NotWav), "{content_type}");
        }
    }
}

#[test]
fn a_wav_answer_with_a_part_that_would_not_be_searched_is_refused() {
    let samples: (&[u8; 4], &[u8]) = (b"data", &[0, 1, 2, 3]);
    let long_format = wav(&[(b"fmt ", &[b' '; 42]), samples], STREAMED);
    let long_samples = wav(&[(b"fmt ", &[0; 16]), samples], Some(1_000));

    for body in [long_format, long_samples] {
        assert_eq!(
            fit_to_save(answer("audio/wav", &body)),
            Err(Refusal::NotWav)
        );
    }
}

#[test]
fn audio_under_another_content_type_is_read_whole() {
    let samples = b"\x00req_9z9\xff";
    let bytes = wav(&[(b"fmt ", &[0; 16]), (b"data", samples)], STREAMED);
    let unnamed = answer("application/octet-stream", &bytes);

    assert_eq!(fit_to_save(unnamed), Err(Refusal::RequestIdRemains));
}

#[test]
fn an_id_that_is_already_zeros_changes_nothing_but_the_note() {
    let cleaned = Recording {
        note: Some(EDITED_NOTE.to_owned()),
        ..json_answer(r#"{"text":" Hi.","x_groq":{"id":"req_000000"}}"#)
    };

    assert_eq!(fit_to_save(cleaned.clone()), Ok(cleaned));
}

#[test]
fn a_body_that_says_json_and_is_not_is_refused() {
    for body in [
        "an error page, not JSON",
        "\u{feff}{\"x_groq\":{\"id\":\"abc\"}}",
        r#"{"x_groq":{"id":"abc"}"#,
        "",
    ] {
        assert_eq!(refusal_of(body), Refusal::NotJson, "{body}");
    }
}

#[test]
fn an_id_that_is_not_a_string_is_refused() {
    for body in [
        r#"{"x_groq":{"id":12345}}"#,
        r#"{"x_groq":{"id":null}}"#,
        r#"{"x_groq":{"id":["req_abc"]}}"#,
        r#"{"x_groq":{"id":{"value":"req_abc"}}}"#,
    ] {
        assert_eq!(refusal_of(body), Refusal::IdNotAString, "{body}");
    }
}

#[test]
fn an_id_that_occurs_more_than_once_is_refused() {
    assert_eq!(
        refusal_of(r#"{"text":" Send req_abc now.","x_groq":{"id":"req_abc"}}"#),
        Refusal::IdNotFoundOnce(2)
    );
    assert_eq!(
        refusal_of(r#"{"id":"abc","x_groq":{"id":"abc"}}"#),
        Refusal::IdNotFoundOnce(2)
    );
}

#[test]
fn an_id_whose_place_cannot_be_found_is_refused() {
    assert_eq!(
        refusal_of(r#"{"x_groq":{"id":"req_\u0061bc"}}"#),
        Refusal::IdNotFoundOnce(0)
    );
    assert_eq!(
        refusal_of(r#"{"x_groq":{"id":""}}"#),
        Refusal::IdNotFoundOnce(0)
    );
}

#[test]
fn a_request_id_anywhere_else_in_the_body_is_refused() {
    for body in [
        r#"{"x_groq":{"id":"req_a1"},"x_groq":{"id":"req_b2"}}"#,
        r#"{"x_groq":{"id":"req_a1"},"x_groq":{}}"#,
        r#"{"id":"req_top","x_groq":{"id":"req_abc"}}"#,
        r#"{"text":" The ticket is req_abc."}"#,
        r#"{"error":{"message":"request req_01abc failed"}}"#,
        r#"["req_a1"]"#,
        r#"{"text":"ends with req_"}"#,
        r#"{"text":"starts with a zero: req_0000a"}"#,
        r#"{"text":"req_00-ab"}"#,
    ] {
        assert_eq!(refusal_of(body), Refusal::RequestIdRemains, "{body}");
    }
}

#[test]
fn a_request_id_in_a_body_that_is_not_json_is_refused() {
    let text = answer("text/plain", b"request req_01abc failed");

    assert_eq!(fit_to_save(text), Err(Refusal::RequestIdRemains));
}

#[test]
fn an_answer_that_names_an_organisation_is_refused() {
    let named = r#"{"error":{"message":"Limit reached in organization `org_01abc`"}}"#;
    let plain = json_answer(r#"{"text":" The organ played."}"#);

    assert_eq!(refusal_of(named), Refusal::NamesAnOrganisation);
    assert_eq!(fit_to_save(plain.clone()), Ok(plain));
}

#[test]
fn a_refusal_never_repeats_the_answer() {
    let refusals = [
        refusal_of("secret-words that are not JSON"),
        refusal_of(r#"{"x_groq":{"id":777123}}"#),
        refusal_of(r#"{"text":"secret-words req_9z9","x_groq":{"id":"req_9z9"}}"#),
        refusal_of(r#"{"text":"secret-words req_9z9"}"#),
        refusal_of(r#"{"text":"secret-words org_9z9"}"#),
        fit_to_save(answer("audio/wav", b"secret-words 9z9")).unwrap_err(),
        fit_to_save(wav_answer(b"secret-words req_9z9", &[0])).unwrap_err(),
    ];

    for refusal in refusals {
        let shown = format!("{refusal} {refusal:?}");
        for private in ["9z9", "777123", "secret-words"] {
            assert!(!shown.contains(private), "{shown}");
        }
    }
}
