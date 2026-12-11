//! Makes an answer from Groq fit to be committed as a recording, or refuses
//! it.
//!
//! Groq puts the id of the request in the `x_groq.id` field of a
//! transcription answer. The id belongs to the account that made the call, so
//! [`fit_to_save`] replaces it with zeros before a live test saves the answer.
//! It fails closed: an answer it cannot clean with certainty is refused, and a
//! refused answer is not saved. A refusal says what was wrong and never
//! repeats any part of the answer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fmt;

use bytes::Bytes;
use serde_json::Value;
use speakmux_core::testkit::Recording;

/// How a request id in an answer starts. The prefix is kept when the id is
/// replaced, so a reader can still see what the field held.
const REQUEST_ID_PREFIX: &[u8] = b"req_";

/// What every character of a replaced request id becomes.
const PLACEHOLDER: u8 = b'0';

/// How an organisation id in an answer starts.
const ORGANISATION_ID_PREFIX: &[u8] = b"org_";

/// The note of a recording whose request id was replaced.
pub(super) const EDITED_NOTE: &str = "Edited after capture: the request id in `x_groq.id` was \
                                      replaced with zeros, because it belongs to the account that \
                                      made the call. Nothing else was changed.";

/// Why an answer is not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The content type says JSON and the body does not parse as JSON, so it
    /// cannot be searched for a request id.
    NotJson,
    /// `x_groq.id` is there and is not a string.
    IdNotAString,
    /// The request id does not occur exactly once in the body as it is
    /// written in `x_groq.id`, so its place is not certain. The number is how
    /// often it occurs.
    IdNotFoundOnce(usize),
    /// After the replacement the body still holds `req_` followed by
    /// something other than zeros.
    RequestIdRemains,
    /// A JSON body holds an organisation id.
    NamesAnOrganisation,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson => f.write_str("the content type says JSON, but the body is not JSON"),
            Self::IdNotAString => f.write_str("`x_groq.id` is not a string"),
            Self::IdNotFoundOnce(found) => write!(
                f,
                "the request id in `x_groq.id` occurs {found} times in the body, not exactly once"
            ),
            Self::RequestIdRemains => {
                f.write_str("the body holds `req_` followed by something other than zeros")
            }
            Self::NamesAnOrganisation => f.write_str("the body names an organisation (`org_`)"),
        }
    }
}

/// `recording` as it may be saved: with the request id in `x_groq.id`
/// replaced by zeros of the same length and [`EDITED_NOTE`] as its note, or
/// unchanged when the body has no such id.
///
/// Only the bytes of the id change. Every other byte of the body is kept, so
/// the recording is still what Groq sent.
///
/// # Errors
///
/// Returns a [`Refusal`], and the recording must then not be saved, when
///
/// - the content type says JSON and the body does not parse as JSON;
/// - `x_groq.id` is not a string;
/// - the id is empty, or does not occur exactly once in the body, which is
///   also the case when it is written there with a JSON escape;
/// - the body, of any content type, still holds `req_` followed by anything
///   but zeros: an id elsewhere in the body, or the id of a key that is
///   written twice;
/// - a JSON body holds `org_`.
pub(super) fn fit_to_save(recording: Recording) -> Result<Recording, Refusal> {
    let recording = without_request_id(recording)?;
    if holds_a_request_id(&recording.body) {
        return Err(Refusal::RequestIdRemains);
    }
    if says_json(&recording) && places_of(&recording.body, ORGANISATION_ID_PREFIX).count() > 0 {
        return Err(Refusal::NamesAnOrganisation);
    }
    Ok(recording)
}

/// `recording` with the id at `x_groq.id` replaced, when its body is JSON
/// and has one.
fn without_request_id(recording: Recording) -> Result<Recording, Refusal> {
    let answer = match serde_json::from_slice::<Value>(&recording.body) {
        Ok(answer) => answer,
        Err(_) if says_json(&recording) => return Err(Refusal::NotJson),
        Err(_) => return Ok(recording),
    };
    let id = match answer
        .get("x_groq")
        .and_then(|extension| extension.get("id"))
    {
        None => return Ok(recording),
        Some(Value::String(id)) => id.as_bytes(),
        Some(_) => return Err(Refusal::IdNotAString),
    };
    if id.is_empty() {
        return Err(Refusal::IdNotFoundOnce(0));
    }
    let places: Vec<usize> = places_of(&recording.body, id).collect();
    let [start] = places[..] else {
        return Err(Refusal::IdNotFoundOnce(places.len()));
    };
    let kept = if id.starts_with(REQUEST_ID_PREFIX) {
        REQUEST_ID_PREFIX.len()
    } else {
        0
    };
    let mut body = recording.body.to_vec();
    body[start + kept..start + id.len()].fill(PLACEHOLDER);
    Ok(Recording {
        body: Bytes::from(body),
        note: Some(EDITED_NOTE.to_owned()),
        ..recording
    })
}

/// Whether `body` holds `req_` followed by anything but zeros.
///
/// What follows is read up to the first byte that is not an ASCII letter, a
/// digit, `-` or `_`. It must be there and must be zeros only, so an id that
/// merely starts with a zero, as Groq's do, is still found.
fn holds_a_request_id(body: &[u8]) -> bool {
    places_of(body, REQUEST_ID_PREFIX).any(|start| {
        let rest = &body[start + REQUEST_ID_PREFIX.len()..];
        let end = rest
            .iter()
            .position(|byte| !(byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
            .unwrap_or(rest.len());
        end == 0 || rest[..end].iter().any(|byte| *byte != PLACEHOLDER)
    })
}

/// Where `needle` starts in `body`, for every occurrence.
fn places_of<'a>(body: &'a [u8], needle: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    body.windows(needle.len())
        .enumerate()
        .filter(move |(_, window)| *window == needle)
        .map(|(start, _)| start)
}

/// Whether the content type of `recording` is JSON.
fn says_json(recording: &Recording) -> bool {
    recording.headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("content-type")
            && value
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("application/json")
    })
}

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

#[test]
fn audio_is_kept_as_it_is() {
    let audio = answer("audio/wav", b"RIFF\x24\x00\x00\x00WAVEfmt \x00\xff{");

    assert_eq!(fit_to_save(audio.clone()), Ok(audio));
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
    let audio = answer("audio/wav", b"RIFF\x00req_");

    assert_eq!(fit_to_save(text), Err(Refusal::RequestIdRemains));
    assert_eq!(fit_to_save(audio), Err(Refusal::RequestIdRemains));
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
    ];

    for refusal in refusals {
        let shown = format!("{refusal} {refusal:?}");
        for private in ["9z9", "777123", "secret-words"] {
            assert!(!shown.contains(private), "{shown}");
        }
    }
}
