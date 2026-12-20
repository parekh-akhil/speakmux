//! What the shared recording checks read, replace and refuse.

use bytes::Bytes;
use serde_json::json;
use speakmux_core::testkit::Recording;

use super::wav::tests::{STREAMED, wav};
use super::{
    FieldRefusal, NotJson, json_of, places_of, replace_with_zeros, says_json, says_wav, searched,
};

fn answer(content_type: &str, body: &[u8]) -> Recording {
    Recording {
        name: "answer".to_owned(),
        status: 200,
        headers: vec![("Content-Type".to_owned(), content_type.to_owned())],
        body: Bytes::copy_from_slice(body),
        note: None,
    }
}

const FORMAT: (&[u8; 4], &[u8]) = (b"fmt ", &[1, 0, 1, 0, 0xc0, 0x5d, 0, 0]);

#[test]
fn a_json_body_is_parsed_whatever_its_content_type_says() {
    for content_type in ["application/json", "text/plain", "audio/wav"] {
        let found = json_of(&answer(content_type, br#"{"a":1}"#)).unwrap();

        assert_eq!(found, Some(json!({ "a": 1 })), "{content_type}");
    }
}

#[test]
fn a_body_that_says_json_and_is_not_is_refused() {
    for content_type in ["application/json", " Application/JSON; charset=utf-8"] {
        let refused = json_of(&answer(content_type, b"<html>busy</html>"));

        assert_eq!(refused, Err(NotJson), "{content_type}");
    }
    assert_eq!(json_of(&answer("audio/mpeg", b"\xff\xfb\x90")), Ok(None));
}

#[test]
fn the_value_is_replaced_with_zeros_and_every_other_byte_is_kept() {
    let body = br#"{ "metadata": {"request_id": "a1b2-c3"}, "text": "a1b2" }"#;

    let replaced = replace_with_zeros(body, &json!("a1b2-c3"), b"").unwrap();

    assert_eq!(
        replaced,
        br#"{ "metadata": {"request_id": "0000000"}, "text": "a1b2" }"#
    );
}

#[test]
fn a_kept_start_is_left_and_only_when_the_value_has_it() {
    let body = br#"{"id":"interactions/abc123","other":"x"}"#;

    let kept = replace_with_zeros(body, &json!("interactions/abc123"), b"interactions/").unwrap();
    let whole = replace_with_zeros(body, &json!("interactions/abc123"), b"req_").unwrap();

    assert_eq!(kept, br#"{"id":"interactions/000000","other":"x"}"#);
    assert_eq!(whole, br#"{"id":"0000000000000000000","other":"x"}"#);
}

#[test]
fn a_value_that_is_not_a_string_is_refused() {
    for field in [json!(12), json!(null), json!({ "id": "x" }), json!(["x"])] {
        let refused = replace_with_zeros(b"{}", &field, b"");

        assert_eq!(refused, Err(FieldRefusal::NotAString), "{field}");
    }
}

#[test]
fn a_value_not_found_exactly_once_is_refused_with_the_count() {
    let twice = br#"{"request_id":"r-1","again":"r-1"}"#;
    let escaped = br#"{"request_id":"r\u002d1"}"#;

    assert_eq!(
        replace_with_zeros(twice, &json!("r-1"), b""),
        Err(FieldRefusal::NotFoundOnce(2))
    );
    assert_eq!(
        replace_with_zeros(escaped, &json!("r-1"), b""),
        Err(FieldRefusal::NotFoundOnce(0))
    );
    assert_eq!(
        replace_with_zeros(br#"{"request_id":""}"#, &json!(""), b""),
        Err(FieldRefusal::NotFoundOnce(0))
    );
}

#[test]
fn of_a_wav_answer_only_the_notes_are_searched() {
    for said in [None, STREAMED] {
        let file = wav(&[FORMAT, (b"LIST", b"INFO"), (b"data", b"req_1")], said);
        let recording = answer("audio/wav", &file);

        let found = searched(&recording).unwrap();

        assert_eq!(found.as_ref(), b"LIST\x04\x00\x00\x00INFO", "{said:?}");
    }
}

#[test]
fn a_body_that_says_wav_and_is_not_has_nothing_searched() {
    assert_eq!(searched(&answer("audio/x-wav", b"{\"error\":1}")), None);
}

#[test]
fn any_other_body_is_searched_whole() {
    for content_type in ["application/json", "audio/mpeg", "audio/ogg"] {
        let recording = answer(content_type, b"abc req_1");
        let found = searched(&recording).unwrap();

        assert_eq!(found.as_ref(), b"abc req_1", "{content_type}");
    }
}

#[test]
fn content_types_are_read_without_case_and_parameters() {
    assert!(says_json(&answer("application/json; charset=utf-8", b"")));
    assert!(says_wav(&answer("Audio/WAV ; rate=24000", b"")));
    assert!(says_wav(&answer("audio/vnd.wave", b"")));
    assert!(!says_wav(&answer("audio/l16", b"")));
    assert!(!says_json(&answer("text/plain", b"")));
}

#[test]
fn places_are_every_start_and_an_empty_needle_has_none() {
    assert_eq!(places_of(b"abab-ab", b"ab").collect::<Vec<_>>(), [0, 2, 5]);
    assert_eq!(places_of(b"abab", b"").count(), 0);
    assert_eq!(places_of(b"a", b"abc").count(), 0);
}
