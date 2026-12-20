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

use std::borrow::Cow;
use std::fmt;

use bytes::Bytes;
use speakmux_core::testkit::Recording;

use crate::recording_check::{
    self, FieldRefusal, NotJson, PLACEHOLDER, places_of, says_json, says_wav, wav,
};

/// How a request id in an answer starts. The prefix is kept when the id is
/// replaced, so a reader can still see what the field held.
const REQUEST_ID_PREFIX: &[u8] = b"req_";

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
    recording_check::searched(recording).ok_or(Refusal::NotWav)
}

/// `recording` with the id at `x_groq.id` replaced, when its body is JSON
/// and has one.
fn without_request_id(recording: Recording) -> Result<Recording, Refusal> {
    let Some(answer) = recording_check::json_of(&recording)? else {
        return Ok(recording);
    };
    let Some(id) = answer
        .get("x_groq")
        .and_then(|extension| extension.get("id"))
    else {
        return Ok(recording);
    };
    let body = recording_check::replace_with_zeros(&recording.body, id, REQUEST_ID_PREFIX)?;
    Ok(Recording {
        body: Bytes::from(body),
        note: Some(EDITED_NOTE.to_owned()),
        ..recording
    })
}

impl From<NotJson> for Refusal {
    fn from(_: NotJson) -> Self {
        Self::NotJson
    }
}

impl From<FieldRefusal> for Refusal {
    fn from(refusal: FieldRefusal) -> Self {
        match refusal {
            FieldRefusal::NotAString => Self::IdNotAString,
            FieldRefusal::NotFoundOnce(found) => Self::IdNotFoundOnce(found),
        }
    }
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
