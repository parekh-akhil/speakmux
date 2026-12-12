//! Makes an answer from Groq fit to be committed as a recording, or refuses
//! it.
//!
//! Groq puts the id of the request in the `x_groq.id` field of a
//! transcription answer. The id belongs to the account that made the call, so
//! [`fit_to_save`] replaces it with zeros before a live test saves the answer.
//! It fails closed: an answer it cannot clean with certainty is refused, and a
//! refused answer is not saved. A refusal says what was wrong and never
//! repeats any part of the answer.
//!
//! A speech answer is a WAV file and is never changed. Its samples are not
//! text, so they are not searched: [`searched`] says which part of an answer
//! is.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod tests;
mod wav;

use std::borrow::Cow;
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

/// The content types that say an answer is a WAV file.
const WAV_TYPES: [&str; 4] = ["audio/wav", "audio/x-wav", "audio/wave", "audio/vnd.wave"];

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
    /// A JSON body, or a chunk of a WAV file other than its samples, holds an
    /// organisation id.
    NamesAnOrganisation,
    /// The content type says WAV and the body is not a WAV file that can be
    /// read with certainty, so its samples cannot be told from the rest.
    NotWav,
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
            Self::NotWav => {
                f.write_str("the content type says WAV, but the body is not a whole WAV file")
            }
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
/// - the content type says WAV and the body is not a whole WAV file;
/// - what is [`searched`] of the body, of any content type, still holds
///   `req_` followed by anything but zeros: an id elsewhere in the body, or
///   the id of a key that is written twice;
/// - a JSON body, or what is searched of a WAV file, holds `org_`.
pub(super) fn fit_to_save(recording: Recording) -> Result<Recording, Refusal> {
    let recording = without_request_id(recording)?;
    refuse_what_remains(&recording)?;
    Ok(recording)
}

/// Refuses `recording` when what is searched of its body still holds a
/// request id, or names an organisation in JSON or in a WAV file.
fn refuse_what_remains(recording: &Recording) -> Result<(), Refusal> {
    let text = searched(recording)?;
    if holds_a_request_id(&text) {
        return Err(Refusal::RequestIdRemains);
    }
    let structured = says_json(recording) || says_wav(recording);
    if structured && places_of(&text, ORGANISATION_ID_PREFIX).count() > 0 {
        return Err(Refusal::NamesAnOrganisation);
    }
    Ok(())
}

/// The bytes of the body of `recording` that are searched for an id.
///
/// That is the whole body, except when the content type says WAV. Samples
/// are not text, and any four bytes occur among them by chance, so of a WAV
/// file only the chunks other than `fmt ` and `data` are searched: the notes
/// an encoder adds, which is where text is written.
///
/// # Errors
///
/// Returns [`Refusal::NotWav`] when the content type says WAV and the body
/// is not a WAV file whose chunks can all be read.
pub(super) fn searched(recording: &Recording) -> Result<Cow<'_, [u8]>, Refusal> {
    if says_wav(recording) {
        let notes = wav::notes(&recording.body).ok_or(Refusal::NotWav)?;
        return Ok(Cow::Owned(notes));
    }
    Ok(Cow::Borrowed(&recording.body))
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
    content_types(recording).any(|said| said.starts_with("application/json"))
}

/// Whether the content type of `recording` is WAV audio.
fn says_wav(recording: &Recording) -> bool {
    content_types(recording).any(|said| {
        let media_type = said.split(';').next().unwrap_or_default().trim_end();
        WAV_TYPES.contains(&media_type)
    })
}

/// What `recording` gives as its content type, in lower case and without
/// leading spaces.
fn content_types(recording: &Recording) -> impl Iterator<Item = String> + '_ {
    recording
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.trim_start().to_ascii_lowercase())
}
