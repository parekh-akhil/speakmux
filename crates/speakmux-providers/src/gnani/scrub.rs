//! Makes an answer from Gnani fit to be committed as a recording, or refuses
//! it.
//!
//! A transcription answer carries the id of the call that was made,
//! `request_id`, and an error answer may carry one too, inside its `error`
//! or `detail` object. [`fit_to_save`] replaces each with zeros of the same
//! length before a live test saves the answer, and says so in the
//! recording's note. It fails closed: an answer it cannot clean with
//! certainty is refused, and a refused answer is not saved. A refusal says
//! what was wrong and never repeats any part of the answer.
//!
//! After the replacements, what is searched of the answer must hold no UUID.
//! A speech answer is audio and is never changed: of a WAV file only the
//! chunks other than its format and its samples are searched. Streamed speech
//! is events, whose ids are replaced as [`events::without_ids`] says.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fmt;

use bytes::Bytes;
use serde_json::Value;
use speakmux_core::testkit::Recording;

use crate::recording_check::events::{self, EventRefusal};
use crate::recording_check::{self, FieldRefusal, NotJson, PLACEHOLDER};

/// The length of a UUID written out: 32 hex digits and 4 hyphens.
const UUID_LENGTH: usize = 36;

/// Where the hyphens of a UUID are.
const UUID_HYPHENS: [usize; 4] = [8, 13, 18, 23];

/// The fields that hold the id of a call, by where they are in an answer.
const ID_FIELDS: [(&str, &str); 3] = [
    ("request_id", "/request_id"),
    ("error.request_id", "/error/request_id"),
    ("detail.request_id", "/detail/request_id"),
];

/// Why an answer is not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The content type says JSON and the body does not parse as JSON.
    NotJson,
    /// A streamed answer cannot be cleaned.
    Events(EventRefusal),
    /// The content type says WAV and the body is not a whole WAV file.
    NotWav,
    /// The field is there and is not a string.
    NotAString(&'static str),
    /// The value of the field does not occur exactly once in the body as it
    /// is written there, so its place is not certain. The number is how
    /// often it occurs.
    NotFoundOnce(&'static str, usize),
    /// What is searched of the body holds a UUID.
    IdRemains,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson => f.write_str("the content type says JSON, but the body is not JSON"),
            Self::Events(refusal) => write!(f, "the events cannot be cleaned: {refusal:?}"),
            Self::NotWav => {
                f.write_str("the content type says WAV, but the body is not a whole WAV file")
            }
            Self::NotAString(field) => write!(f, "`{field}` is not a string"),
            Self::NotFoundOnce(field, found) => write!(
                f,
                "the value of `{field}` occurs {found} times in the body, not exactly once"
            ),
            Self::IdRemains => f.write_str("the body holds a UUID"),
        }
    }
}

/// `recording` as it may be saved: with every id of the call replaced by
/// zeros of the same length and a note that names what was replaced, or
/// unchanged when it holds no such id, or only ids already replaced.
///
/// Only the bytes of the ids change. Every other byte is kept, so the
/// recording is still what Gnani sent.
///
/// # Errors
///
/// Returns a [`Refusal`], and the recording must then not be saved, when the
/// content type says JSON and the body does not parse; when an id is not a
/// string, or does not occur exactly once in the body; when the content type
/// says WAV and the body is not a whole WAV file; and when what is searched
/// of the body still holds a UUID.
pub(super) fn fit_to_save(recording: Recording) -> Result<Recording, Refusal> {
    let answer = recording_check::json_of(&recording).map_err(|NotJson| Refusal::NotJson)?;
    let recording = match &answer {
        Some(answer) => without_ids(answer, recording)?,
        None if events::says_events(&recording) => without_event_ids(recording)?,
        None => recording,
    };
    let searched = recording_check::searched(&recording).ok_or(Refusal::NotWav)?;
    if uuids(&searched).next().is_some() {
        return Err(Refusal::IdRemains);
    }
    Ok(recording)
}

/// `recording`, an event stream, with the ids of the call replaced.
fn without_event_ids(recording: Recording) -> Result<Recording, Refusal> {
    let (recording, replaced) = events::without_ids(recording).map_err(Refusal::Events)?;
    if replaced.is_empty() {
        return Ok(recording);
    }
    let names: Vec<&str> = replaced.iter().map(String::as_str).collect();
    Ok(Recording {
        note: Some(note(&names)),
        ..recording
    })
}

/// `recording`, whose body is `answer`, with the ids of the call replaced.
fn without_ids(answer: &Value, recording: Recording) -> Result<Recording, Refusal> {
    let mut body = recording.body.to_vec();
    let mut replaced = Vec::new();
    for (field, pointer) in ID_FIELDS {
        let Some(value) = answer.pointer(pointer) else {
            continue;
        };
        if is_replaced(value) {
            continue;
        }
        body =
            recording_check::replace_with_zeros(&body, value, b"").map_err(
                |refusal| match refusal {
                    FieldRefusal::NotAString => Refusal::NotAString(field),
                    FieldRefusal::NotFoundOnce(found) => Refusal::NotFoundOnce(field, found),
                },
            )?;
        replaced.push(field);
    }
    if replaced.is_empty() {
        return Ok(recording);
    }
    Ok(Recording {
        body: Bytes::from(body),
        note: Some(note(&replaced)),
        ..recording
    })
}

/// Whether `value` is a string of zeros, the form a replaced id has.
fn is_replaced(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| !text.is_empty() && text.bytes().all(|byte| byte == PLACEHOLDER))
}

/// Every run of bytes in `body` that is written as a UUID.
fn uuids(body: &[u8]) -> impl Iterator<Item = &[u8]> {
    body.windows(UUID_LENGTH).filter(|window| {
        window.iter().enumerate().all(|(place, byte)| {
            if UUID_HYPHENS.contains(&place) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

/// The note of a recording whose `replaced` fields were replaced.
fn note(replaced: &[&str]) -> String {
    let fields = replaced
        .iter()
        .map(|field| format!("`{field}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Edited after capture: {fields} replaced with zeros, because they belong to the call \
         that was made. Nothing else was changed."
    )
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use speakmux_core::testkit::Recording;

    use super::{Refusal, fit_to_save};

    fn json(body: &str) -> Recording {
        Recording {
            name: "stt_sync".to_owned(),
            status: 200,
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: Bytes::copy_from_slice(body.as_bytes()),
            note: None,
        }
    }

    #[test]
    fn the_request_id_is_replaced_and_named_in_the_note() {
        let saved = fit_to_save(json(
            r#"{"success":true,"request_id":"9f1c2d3e-4a5b-4c6d-8e7f-0a1b2c3d4e5f","transcript":"hi"}"#,
        ))
        .unwrap();

        assert_eq!(
            saved.body,
            r#"{"success":true,"request_id":"000000000000000000000000000000000000","transcript":"hi"}"#
        );
        assert!(saved.note.unwrap().contains("`request_id`"));
    }

    #[test]
    fn an_id_inside_an_error_is_replaced() {
        let saved = fit_to_save(json(
            r#"{"success":false,"error":{"type":"X","message":"m","request_id":"req-123"}}"#,
        ))
        .unwrap();

        assert!(saved.body.windows(7).all(|window| window != b"req-123"));
        assert!(saved.note.unwrap().contains("`error.request_id`"));
    }

    #[test]
    fn a_saved_recording_passes_unchanged() {
        let clean = json(r#"{"success":true,"request_id":"0000","transcript":"hi"}"#);

        assert_eq!(fit_to_save(clean.clone()), Ok(clean));
    }

    #[test]
    fn an_id_that_is_not_a_string_is_refused() {
        let refused = fit_to_save(json(r#"{"request_id":4711}"#));

        assert_eq!(refused, Err(Refusal::NotAString("request_id")));
    }

    #[test]
    fn a_uuid_elsewhere_is_refused() {
        let refused = fit_to_save(json(
            r#"{"transcript":"9f1c2d3e-4a5b-4c6d-8e7f-0a1b2c3d4e5f"}"#,
        ));

        assert_eq!(refused, Err(Refusal::IdRemains));
    }

    #[test]
    fn the_ids_of_a_stream_are_replaced_and_a_uuid_elsewhere_is_refused() {
        let stream = |body: &str| Recording {
            headers: vec![("content-type".to_owned(), "text/event-stream".to_owned())],
            ..json(body)
        };
        let saved = fit_to_save(stream(
            "event: start\ndata: {\"request_id\":\"r-7\",\"text\":\"hi\"}\n\n",
        ))
        .unwrap();
        assert_eq!(
            saved.body,
            "event: start\ndata: {\"request_id\":\"000\",\"text\":\"hi\"}\n\n"
        );
        assert!(saved.note.unwrap().contains("`request_id`"));

        let refused = fit_to_save(stream(
            "data: {\"trace\":\"9f1c2d3e-4a5b-4c6d-8e7f-0a1b2c3d4e5f\"}\n\n",
        ));
        assert_eq!(refused, Err(Refusal::IdRemains));
    }

    #[test]
    fn a_body_that_says_json_and_is_not_is_refused() {
        assert_eq!(fit_to_save(json("not json")), Err(Refusal::NotJson));
    }
}
