//! Makes an answer from Deepgram fit to be committed as a recording, or
//! refuses it.
//!
//! A transcription answer carries ids of the call that was made: the
//! request id, the SHA-256 of the clip and the `id` of each utterance, and an
//! error answer carries its request id. [`fit_to_save`] replaces each with
//! zeros of the same length before a live test saves the answer, and says so
//! in the recording's note. It fails closed: an answer it cannot clean with
//! certainty is refused, and a refused answer is not saved. A refusal says
//! what was wrong and never repeats any part of the answer.
//!
//! After the replacements, what is searched of the answer must hold no UUID
//! but those of Deepgram's models (`metadata.models` and the keys of
//! `metadata.model_info`), which name a model and not an account. A speech
//! answer is audio and is never changed: of a WAV file only the chunks other
//! than its format and its samples are searched.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod tests;

use std::collections::BTreeSet;
use std::fmt;

use bytes::Bytes;
use serde_json::Value;
use speakmux_core::testkit::Recording;

use crate::recording_check::{self, FieldRefusal, NotJson, PLACEHOLDER};

/// What `metadata.transaction_key` holds when it holds nothing of the call.
const NO_TRANSACTION_KEY: &str = "deprecated";

/// The length of a UUID written out: 32 hex digits and 4 hyphens.
const UUID_LENGTH: usize = 36;

/// Where the hyphens of a UUID are.
const UUID_HYPHENS: [usize; 4] = [8, 13, 18, 23];

/// Why an answer is not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The content type says JSON and the body does not parse as JSON.
    NotJson,
    /// The content type says WAV and the body is not a whole WAV file.
    NotWav,
    /// The field is there and is not a string.
    NotAString(&'static str),
    /// The value of the field does not occur exactly once in the body as it
    /// is written there, so its place is not certain. The number is how
    /// often it occurs.
    NotFoundOnce(&'static str, usize),
    /// What is searched of the body holds a UUID that is not a model's.
    IdRemains,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson => f.write_str("the content type says JSON, but the body is not JSON"),
            Self::NotWav => {
                f.write_str("the content type says WAV, but the body is not a whole WAV file")
            }
            Self::NotAString(field) => write!(f, "`{field}` is not a string"),
            Self::NotFoundOnce(field, found) => write!(
                f,
                "the value of `{field}` occurs {found} times in the body, not exactly once"
            ),
            Self::IdRemains => f.write_str("the body holds a UUID that is not a model's"),
        }
    }
}

/// `recording` as it may be saved: with every id of the call replaced by
/// zeros of the same length and a note that names what was replaced, or
/// unchanged when it holds no such id, or only ids already replaced.
///
/// Only the bytes of the ids change. Every other byte is kept, so the
/// recording is still what Deepgram sent.
///
/// # Errors
///
/// Returns a [`Refusal`], and the recording must then not be saved, when the
/// content type says JSON and the body does not parse; when an id is not a
/// string, or does not occur exactly once in the body; when the content type
/// says WAV and the body is not a whole WAV file; and when what is searched
/// of the body still holds a UUID that is not a model's.
pub(super) fn fit_to_save(recording: Recording) -> Result<Recording, Refusal> {
    let answer = recording_check::json_of(&recording).map_err(|NotJson| Refusal::NotJson)?;
    let mut models = BTreeSet::new();
    let recording = match &answer {
        Some(answer) => {
            models = model_ids(answer);
            without_ids(answer, recording)?
        }
        None => recording,
    };
    let searched = recording_check::searched(&recording).ok_or(Refusal::NotWav)?;
    if uuids(&searched).any(|found| !models.contains(found)) {
        return Err(Refusal::IdRemains);
    }
    Ok(recording)
}

/// `recording`, whose body is `answer`, with the ids of the call replaced.
fn without_ids(answer: &Value, recording: Recording) -> Result<Recording, Refusal> {
    let mut body = recording.body.to_vec();
    let mut replaced = Vec::new();
    for (field, value) in ids(answer) {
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
        if !replaced.contains(&field) {
            replaced.push(field);
        }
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

/// The fields of `answer` that hold an id of the call, by name.
fn ids(answer: &Value) -> Vec<(&'static str, &Value)> {
    let key = answer
        .pointer("/metadata/transaction_key")
        .filter(|key| key.as_str() != Some(NO_TRANSACTION_KEY));
    let mut found: Vec<(&'static str, Option<&Value>)> = vec![
        (
            "metadata.request_id",
            answer.pointer("/metadata/request_id"),
        ),
        ("metadata.sha256", answer.pointer("/metadata/sha256")),
        ("metadata.transaction_key", key),
        ("request_id", answer.get("request_id")),
    ];
    let utterances = answer
        .pointer("/results/utterances")
        .and_then(Value::as_array);
    for utterance in utterances.into_iter().flatten() {
        found.push(("results.utterances[].id", utterance.get("id")));
    }
    found
        .into_iter()
        .filter_map(|(field, value)| value.map(|value| (field, value)))
        .collect()
}

/// Whether `value` is a string of zeros, the form a replaced id has.
fn is_replaced(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| !text.is_empty() && text.bytes().all(|byte| byte == PLACEHOLDER))
}

/// The UUIDs of Deepgram's models that `answer` names.
fn model_ids(answer: &Value) -> BTreeSet<Vec<u8>> {
    let listed = answer
        .pointer("/metadata/models")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    let described = answer
        .pointer("/metadata/model_info")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|info| info.keys().map(String::as_str));
    listed
        .chain(described)
        .map(|id| id.as_bytes().to_vec())
        .collect()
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
