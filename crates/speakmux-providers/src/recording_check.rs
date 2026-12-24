//! What the scrubbers of every provider share: they make a captured answer
//! fit to be committed as a recording, or refuse it.
//!
//! A scrubber replaces what ties an answer to the account that made the call,
//! such as a request id, with zeros of the same length, and keeps every other
//! byte. It fails closed: an answer it cannot clean with certainty is
//! refused. The pieces here know nothing of any provider: they read the
//! content type of a recording, parse a body that says JSON, replace one
//! string field, and say which part of a body is searched for ids.
//!
//! A WAV answer is never changed. Its samples are not text, and any bytes
//! occur among them by chance, so only its other chunks are searched: see
//! [`searched`].
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "recording_check_events.rs"]
pub(crate) mod events;
#[path = "recording_check_tests.rs"]
mod tests;
#[path = "recording_check_wav.rs"]
pub(crate) mod wav;

use std::borrow::Cow;

use serde_json::Value;
use speakmux_core::testkit::Recording;

/// What every character of a replaced value becomes.
pub(crate) const PLACEHOLDER: u8 = b'0';

/// The content types that say an answer is a WAV file.
const WAV_TYPES: [&str; 4] = ["audio/wav", "audio/x-wav", "audio/wave", "audio/vnd.wave"];

/// The content type of a recording says JSON and its body is not JSON, so it
/// cannot be searched for what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotJson;

/// Why one field of a JSON body was not replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldRefusal {
    /// The field is there and is not a string.
    NotAString,
    /// The value is empty, or does not occur exactly once in the body as it
    /// is written there, so its place is not certain. The number is how often
    /// it occurs.
    NotFoundOnce(usize),
}

/// The body of `recording` as JSON, or `None` when it is not JSON and its
/// content type does not say it is.
///
/// # Errors
///
/// Returns [`NotJson`] when the content type says JSON and the body does not
/// parse.
pub(crate) fn json_of(recording: &Recording) -> Result<Option<Value>, NotJson> {
    match serde_json::from_slice::<Value>(&recording.body) {
        Ok(answer) => Ok(Some(answer)),
        Err(_) if says_json(recording) => Err(NotJson),
        Err(_) => Ok(None),
    }
}

/// `body` with the string `field` holds replaced by [`PLACEHOLDER`]s of the
/// same length. When the value starts with `kept`, that start is left as it
/// is, so a reader can still see what the field held.
///
/// Only the bytes of the value change: every other byte of `body` is kept.
///
/// # Errors
///
/// Returns [`FieldRefusal::NotAString`] when `field` is not a string, and
/// [`FieldRefusal::NotFoundOnce`] when the value is empty or does not occur
/// exactly once in `body`, which is also the case when it is written there
/// with a JSON escape.
pub(crate) fn replace_with_zeros(
    body: &[u8],
    field: &Value,
    kept: &[u8],
) -> Result<Vec<u8>, FieldRefusal> {
    let Value::String(value) = field else {
        return Err(FieldRefusal::NotAString);
    };
    let value = value.as_bytes();
    if value.is_empty() {
        return Err(FieldRefusal::NotFoundOnce(0));
    }
    let places: Vec<usize> = places_of(body, value).collect();
    let [start] = places[..] else {
        return Err(FieldRefusal::NotFoundOnce(places.len()));
    };
    let kept = if value.starts_with(kept) {
        kept.len()
    } else {
        0
    };
    let mut body = body.to_vec();
    body[start + kept..start + value.len()].fill(PLACEHOLDER);
    Ok(body)
}

/// The bytes of the body of `recording` that are searched for an id, or
/// `None` when the content type says WAV and the body is not a WAV file
/// whose chunks can all be read.
///
/// That is the whole body, except when the content type says WAV: of a WAV
/// file only the chunks other than `fmt ` and `data` are searched, the notes
/// an encoder adds, which is where text is written.
pub(crate) fn searched(recording: &Recording) -> Option<Cow<'_, [u8]>> {
    if says_wav(recording) {
        return wav::notes(&recording.body).map(Cow::Owned);
    }
    Some(Cow::Borrowed(&recording.body))
}

/// Where `needle` starts in `body`, for every occurrence. An empty needle
/// occurs nowhere.
pub(crate) fn places_of<'a>(body: &'a [u8], needle: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    body.windows(needle.len().max(1))
        .enumerate()
        .filter(move |(_, window)| *window == needle)
        .map(|(start, _)| start)
}

/// Whether the content type of `recording` is JSON.
pub(crate) fn says_json(recording: &Recording) -> bool {
    content_types(recording).any(|said| said.starts_with("application/json"))
}

/// Whether the content type of `recording` is WAV audio.
pub(crate) fn says_wav(recording: &Recording) -> bool {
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
