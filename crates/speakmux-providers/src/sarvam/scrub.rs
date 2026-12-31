//! Makes an answer from Sarvam fit to be committed as a recording, or refuses
//! it.
//!
//! A JSON answer carries the id of the call that was made, `request_id`, and
//! an error answer has it inside its `error` object. [`fit_to_save`] replaces
//! it with zeros of the same length before a live test saves the answer, and
//! says so in the recording's note. It fails closed: an answer it cannot clean
//! with certainty, or that still holds a UUID, is refused and not saved. A
//! refusal never repeats any part of the answer. Audio is never changed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bytes::Bytes;
use speakmux_core::testkit::Recording;

use crate::recording_check::{self, PLACEHOLDER};

/// Where an answer may hold the id of its call.
const ID_FIELDS: [&str; 2] = ["/request_id", "/error/request_id"];

/// The note of a recording whose id was replaced.
const NOTE: &str = "Edited after capture: `request_id` replaced with zeros, because it belongs to \
     the call that was made. Nothing else was changed.";

/// `recording` as it may be saved: with the id of the call replaced by zeros
/// and a note that says so, or unchanged when it holds none, or only one that
/// is already replaced.
///
/// # Errors
///
/// Returns why the recording must not be saved, in fixed text.
pub(super) fn fit_to_save(mut recording: Recording) -> Result<Recording, &'static str> {
    let answer = recording_check::json_of(&recording)
        .map_err(|_| "the content type says JSON, but the body is not JSON")?;
    for id in ID_FIELDS
        .iter()
        .filter_map(|place| answer.as_ref()?.pointer(place))
        .filter(|id| !id.is_null())
    {
        let zeros = |text: &str| text.bytes().all(|byte| byte == PLACEHOLDER);
        if id.as_str().is_some_and(|id| !id.is_empty() && zeros(id)) {
            continue;
        }
        let body = recording_check::replace_with_zeros(&recording.body, id, b"")
            .map_err(|_| "the id of the call cannot be replaced with certainty")?;
        recording.body = Bytes::from(body);
        recording.note = Some(NOTE.to_owned());
    }
    let searched = recording_check::searched(&recording)
        .ok_or("the content type says WAV, but the body is not a whole WAV file")?;
    if searched.windows(36).any(is_uuid) {
        return Err("the body holds a UUID");
    }
    Ok(recording)
}

/// Whether `text`, 36 bytes, is written as a UUID.
fn is_uuid(text: &[u8]) -> bool {
    text.iter().enumerate().all(|(place, byte)| match place {
        8 | 13 | 18 | 23 => *byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    })
}

#[test]
fn an_id_is_replaced_and_an_answer_that_keeps_one_is_refused() {
    const ID: &str = "20261231_9f1c2d3e-4a5b-4c6d-8e7f-0a1b2c3d4e5f";
    let json = |body: String| Recording {
        name: "stt_sync".to_owned(),
        status: 200,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Bytes::from(body),
        note: None,
    };
    for body in [
        format!(r#"{{"request_id":"{ID}","transcript":"hi"}}"#),
        format!(r#"{{"error":{{"request_id":"{ID}","message":"no"}}}}"#),
    ] {
        let saved = fit_to_save(json(body.clone())).unwrap();
        assert_eq!(saved.body, body.replace(ID, &"0".repeat(ID.len())));
        assert_eq!(saved.note.as_deref(), Some(NOTE));
        assert_eq!(fit_to_save(saved.clone()), Ok(saved));
    }
    let none = json(r#"{"request_id":null,"transcript":"hi"}"#.to_owned());
    assert_eq!(fit_to_save(none.clone()), Ok(none));
    for refused in [
        r#"{"request_id":7}"#.to_owned(),
        format!(r#"{{"trace":"{ID}"}}"#),
        "not json".to_owned(),
    ] {
        assert!(fit_to_save(json(refused)).is_err());
    }
}
