//! Reads the text and the word timings of a transcription from what the
//! model produced.
//!
//! A text part may carry annotations; the timing of a word is one of the type
//! `word_info`, as <https://ai.google.dev/gemini-api/docs/transcribe> shows:
//!
//! ```json
//! {"type": "word_info", "text": "Hello", "speaker": "spk_1",
//!  "start_offset": "0.100s", "end_offset": "0.400s"}
//! ```
//!
//! An offset is a number of seconds followed by `s`.
//!
//! An answer with a text part whose text is empty, as a clip of silence may
//! give, is an empty transcript. An answer with no text part at all is an
//! answer that cannot be used (`InvalidResponse`): Google documents neither
//! for silence, so which one it sends is seen only on a live call.

use serde_json::Value;
use speakmux_core::speech::{ProviderError, SttDetail, Word};

use super::error::invalid_response;
use super::interaction::{Borrowed, Content};

/// The type of a text part.
const TEXT: &str = "text";

/// The type of the annotation that times one word.
const WORD_INFO: &str = "word_info";

/// The text of `outputs`, the parts of what the model produced, and the
/// words when `detail` asks for them.
///
/// The text is that of every text part, joined in order. Text parts whose
/// text is empty give empty text, which is a success; no text part at all is
/// an error, below. The words are the `word_info` annotations of the text
/// parts, in order; with any other detail the annotations are not read.
///
/// # Errors
///
/// Returns an `InvalidResponse` error, with fixed text, when no part is a
/// text part with a `text` string, and, when `detail` asks for words, when a
/// `word_info` annotation has no `text` string or an offset that is not a
/// number of seconds of zero or more followed by `s`.
pub(super) fn read(
    status: u16,
    outputs: &[Content<'_>],
    detail: SttDetail,
) -> Result<(String, Vec<Word>), ProviderError> {
    let texts: Vec<&Content<'_>> = outputs
        .iter()
        .filter(|part| part.kind == TEXT && part.text.is_some())
        .collect();
    if texts.is_empty() {
        return Err(invalid_response(
            status,
            "the provider's transcription answer has no text",
        ));
    }
    let text = texts
        .iter()
        .filter_map(|part| part.text.as_ref().map(Borrowed::as_str))
        .collect::<String>();
    if detail != SttDetail::Words {
        return Ok((text, Vec::new()));
    }
    let words = texts
        .iter()
        .flat_map(|part| part.annotations.iter().flatten())
        .filter(|annotation| annotation.get("type").and_then(Value::as_str) == Some(WORD_INFO))
        .map(word_of)
        .collect::<Option<Vec<Word>>>()
        .ok_or_else(|| {
            invalid_response(
                status,
                "the provider's transcription answer holds a word timing that cannot be read",
            )
        })?;
    Ok((text, words))
}

/// The word a `word_info` annotation times, or `None` when it cannot be
/// read.
fn word_of(annotation: &Value) -> Option<Word> {
    let offset = |field: &str| seconds(annotation.get(field)?.as_str()?);
    Some(Word {
        word: annotation.get("text")?.as_str()?.to_owned(),
        start: offset("start_offset")?,
        end: offset("end_offset")?,
    })
}

/// The seconds of an offset written as `<seconds>s`, such as `0.100s`, when
/// they are a finite number of zero or more.
fn seconds(offset: &str) -> Option<f64> {
    let seconds: f64 = offset.strip_suffix('s')?.parse().ok()?;
    (seconds.is_finite() && seconds >= 0.0).then_some(seconds)
}
