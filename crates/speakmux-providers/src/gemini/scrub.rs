//! Makes an answer from the Gemini API fit to be committed as a recording,
//! or refuses it.
//!
//! An interaction carries the ids of the call that was made: its own `id`,
//! `interactions/...`, and the `id` of each step. [`fit_to_save`] replaces
//! each with zeros of the same length, keeping the start `interactions/` or
//! `step_`, before a live test saves the answer, and says so in the
//! recording's note. It fails closed: an answer it cannot clean with
//! certainty is refused, and a refused answer is not saved. A refusal says
//! what was wrong and never repeats any part of the answer.
//!
//! After the replacements, the answer must hold no other interaction id, no
//! project number (`projects/` and a digit, which Google's older error
//! details carry) and nothing that starts as a Google API key does (`AIza`).
//! The base64 of a speech answer is left out of that search, since any four
//! characters occur in it by chance. It is decoded instead: a WAV file is
//! searched the same way in its chunks other than its format and its
//! samples, and raw PCM, which holds samples only, is not searched.
//!
//! A streamed answer is events, whose ids are replaced as
//! [`events::without_ids`] says; the raw PCM in them is not searched.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod tests;

use std::collections::BTreeSet;
use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use serde_json::Value;
use speakmux_core::testkit::Recording;

use crate::recording_check::events::{self, EventRefusal};
use crate::recording_check::{self, FieldRefusal, NotJson, PLACEHOLDER, places_of, wav};

/// How the id of an interaction starts. The start is kept.
const INTERACTION_PREFIX: &[u8] = b"interactions/";

/// How the id of a step starts, when it starts so. The start is kept.
const STEP_PREFIX: &[u8] = b"step_";

/// How a project is named in Google's older error details.
const PROJECT_PREFIX: &[u8] = b"projects/";

/// How a Google API key starts.
const KEY_PREFIX: &[u8] = b"AIza";

/// Why an answer is not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The content type says JSON and the body does not parse as JSON.
    NotJson,
    /// A streamed answer cannot be cleaned.
    Events(EventRefusal),
    /// The field is there and is not a string.
    NotAString(&'static str),
    /// The value of the field does not occur exactly once in the body as it
    /// is written there, so its place is not certain. The number is how
    /// often it occurs.
    NotFoundOnce(&'static str, usize),
    /// The body still holds an interaction id that is not zeros.
    IdRemains,
    /// The body names a project by its number.
    NamesAProject,
    /// The body holds what starts as a Google API key.
    HoldsAKey,
    /// The audio of a speech answer is not base64.
    NotBase64,
    /// A WAV file, the body or the audio of a speech answer, cannot be read
    /// whole.
    NotWav,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson => f.write_str("the content type says JSON, but the body is not JSON"),
            Self::Events(refusal) => write!(f, "the events cannot be cleaned: {refusal:?}"),
            Self::NotAString(field) => write!(f, "`{field}` is not a string"),
            Self::NotFoundOnce(field, found) => write!(
                f,
                "the value of `{field}` occurs {found} times in the body, not exactly once"
            ),
            Self::IdRemains => f.write_str("the body holds an interaction id that is not zeros"),
            Self::NamesAProject => f.write_str("the body names a project by its number"),
            Self::HoldsAKey => f.write_str("the body holds what starts as a Google API key"),
            Self::NotBase64 => f.write_str("the audio of the answer is not base64"),
            Self::NotWav => f.write_str("a WAV file of the answer cannot be read whole"),
        }
    }
}

/// `recording` as it may be saved: with every id of the call replaced by
/// zeros of the same length and a note that names what was replaced, or
/// unchanged when it holds no such id, or only ids already replaced.
///
/// Only the bytes of the ids change. Every other byte is kept, so the
/// recording is still what Google sent.
///
/// # Errors
///
/// Returns a [`Refusal`], and the recording must then not be saved, when the
/// content type says JSON and the body does not parse; when an id or an
/// audio part's data is not a string, or an id or a part's data does not
/// occur exactly once in the body; when audio is not base64, or is a WAV
/// file that cannot be read whole, as is a body whose content type says WAV;
/// and when what is searched still holds an interaction id, a project number
/// or the start of a key.
pub(super) fn fit_to_save(recording: Recording) -> Result<Recording, Refusal> {
    if events::says_events(&recording) {
        return fit_events(recording);
    }
    let answer = recording_check::json_of(&recording).map_err(|NotJson| Refusal::NotJson)?;
    let Some(answer) = answer else {
        let searched = recording_check::searched(&recording).ok_or(Refusal::NotWav)?;
        refuse_what_remains(&searched)?;
        return Ok(recording);
    };
    let recording = without_ids(&answer, recording)?;
    let mut searched = recording.body.to_vec();
    for data in audio_data(&answer) {
        let notes = notes_of(data)?;
        refuse_what_remains(&notes)?;
        searched = recording_check::replace_with_zeros(&searched, data, b"")
            .map_err(|refusal| field_refusal("steps[].content[].data", refusal))?;
    }
    refuse_what_remains(&searched)?;
    Ok(recording)
}

/// [`fit_to_save`] for a streamed answer.
fn fit_events(recording: Recording) -> Result<Recording, Refusal> {
    let (recording, replaced) = events::without_ids(recording).map_err(Refusal::Events)?;
    let mut spoken = BTreeSet::new();
    for event in events::data_of(&recording).map_err(Refusal::Events)? {
        let audio = event.pointer("/delta/data").and_then(Value::as_str);
        spoken.extend(audio.filter(|audio| !audio.is_empty()).map(str::to_owned));
    }
    let mut searched = recording.body.to_vec();
    for audio in spoken {
        searched = events::field_with_zeros(&searched, "data", &audio).map_err(Refusal::Events)?;
    }
    refuse_what_remains(&searched)?;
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
    for (field, value, kept) in ids(answer) {
        if is_replaced(value, kept) {
            continue;
        }
        body = recording_check::replace_with_zeros(&body, value, kept)
            .map_err(|refusal| field_refusal(field, refusal))?;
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

/// The fields of `answer` that hold an id of the call, by name, each with
/// the start that is kept.
fn ids(answer: &Value) -> Vec<(&'static str, &Value, &'static [u8])> {
    let mut found = Vec::new();
    if let Some(id) = answer.get("id") {
        found.push(("id", id, INTERACTION_PREFIX));
    }
    for step in steps(answer) {
        if let Some(id) = step.get("id") {
            found.push(("steps[].id", id, STEP_PREFIX));
        }
    }
    found
}

/// The steps of an interaction, none for any other answer.
fn steps(answer: &Value) -> impl Iterator<Item = &Value> {
    answer
        .get("steps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// The `data` of every audio part of every step, as it is written.
fn audio_data(answer: &Value) -> impl Iterator<Item = &Value> {
    steps(answer)
        .filter_map(|step| step.get("content")?.as_array())
        .flatten()
        .filter(|part| part.get("type").and_then(Value::as_str) == Some("audio"))
        .filter_map(|part| part.get("data"))
}

/// What is searched of the audio whose base64 is `data`: the chunks of a WAV
/// file other than its format and its samples, and nothing of raw PCM.
fn notes_of(data: &Value) -> Result<Vec<u8>, Refusal> {
    let Value::String(data) = data else {
        return Err(Refusal::NotAString("steps[].content[].data"));
    };
    let audio = STANDARD.decode(data).map_err(|_| Refusal::NotBase64)?;
    if audio.starts_with(b"RIFF") {
        return wav::notes(&audio).ok_or(Refusal::NotWav);
    }
    Ok(Vec::new())
}

/// Whether `value` is a string that is `kept` followed by zeros only, or
/// zeros only: the form of a replaced id.
fn is_replaced(value: &Value, kept: &[u8]) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    let rest = text
        .as_bytes()
        .strip_prefix(kept)
        .unwrap_or(text.as_bytes());
    !rest.is_empty() && rest.iter().all(|byte| *byte == PLACEHOLDER)
}

/// Refuses `text` when it holds an interaction id that is not zeros, a
/// project number or the start of a key.
fn refuse_what_remains(text: &[u8]) -> Result<(), Refusal> {
    let after = |prefix: &'static [u8]| {
        places_of(text, prefix).map(move |start| &text[start + prefix.len()..])
    };
    let unreplaced = |rest: &[u8]| {
        let end = rest
            .iter()
            .position(|byte| !(byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
            .unwrap_or(rest.len());
        end == 0 || rest[..end].iter().any(|byte| *byte != PLACEHOLDER)
    };
    if after(INTERACTION_PREFIX).any(unreplaced) {
        return Err(Refusal::IdRemains);
    }
    if after(PROJECT_PREFIX).any(|rest| rest.first().is_some_and(u8::is_ascii_digit)) {
        return Err(Refusal::NamesAProject);
    }
    if places_of(text, KEY_PREFIX).next().is_some() {
        return Err(Refusal::HoldsAKey);
    }
    Ok(())
}

/// The refusal for `field` that [`recording_check::replace_with_zeros`]
/// gave.
fn field_refusal(field: &'static str, refusal: FieldRefusal) -> Refusal {
    match refusal {
        FieldRefusal::NotAString => Refusal::NotAString(field),
        FieldRefusal::NotFoundOnce(found) => Refusal::NotFoundOnce(field, found),
    }
}

/// The note of a recording whose `replaced` fields were replaced.
fn note(replaced: &[&str]) -> String {
    let fields = replaced
        .iter()
        .map(|field| format!("`{field}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Edited after capture: {fields} replaced with zeros after their start, because they \
         belong to the call that was made. Nothing else was changed."
    )
}
