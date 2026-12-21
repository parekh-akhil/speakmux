//! Reads Deepgram's answer to a transcription.
//!
//! The answer is described at
//! <https://developers.deepgram.com/docs/pre-recorded-audio>,
//! <https://developers.deepgram.com/docs/utterances> and
//! <https://developers.deepgram.com/docs/language-detection>:
//!
//! ```json
//! {"metadata": {"request_id": "...", "duration": 2.5, ...},
//!  "results": {"channels": [{"detected_language": "hi", "language_confidence": 0.9,
//!                            "alternatives": [{"transcript": "...", "confidence": 0.98,
//!                                              "words": [{"word": "...", "start": 0.1, "end": 0.4,
//!                                                         "confidence": 0.99,
//!                                                         "punctuated_word": "..."}]}]}],
//!              "utterances": [{"start": 0.1, "end": 2.4, "transcript": "...", ...}]}}
//! ```

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use speakmux_core::speech::{ProviderError, Segment, SttDetail, Transcript, Word};

use super::error::invalid_response;

/// A number of seconds or a score: a JSON number that is finite and not
/// negative. A score is at most 1 as well, which [`Score`] checks.
#[derive(Deserialize)]
#[serde(try_from = "f64")]
struct NotNegative(f64);

impl TryFrom<f64> for NotNegative {
    type Error = &'static str;

    fn try_from(number: f64) -> Result<Self, Self::Error> {
        if number.is_finite() && number >= 0.0 {
            Ok(Self(number))
        } else {
            Err("not a finite number of zero or more")
        }
    }
}

/// A score from 0 to 1.
#[derive(Deserialize)]
#[serde(try_from = "f64")]
struct Score(f32);

impl TryFrom<f64> for Score {
    type Error = &'static str;

    fn try_from(number: f64) -> Result<Self, Self::Error> {
        if (0.0..=1.0).contains(&number) {
            // A number from 0 to 1 fits an `f32`, with less precision.
            Ok(Self(number as f32))
        } else {
            Err("not a score from 0 to 1")
        }
    }
}

/// A word of an alternative. Smart formatting adds `punctuated_word`, the
/// word as it is written in the transcript.
#[derive(Deserialize)]
struct TimedWord {
    word: String,
    start: f64,
    end: f64,
    #[serde(default)]
    punctuated_word: Option<String>,
}

/// An utterance, which becomes a segment.
#[derive(Deserialize)]
struct Utterance {
    start: f64,
    end: f64,
    transcript: String,
}

/// Reads a successful answer to a request that asked for `detail` and named
/// `language`, or none.
///
/// The text and the confidence are those of the first alternative of the
/// first channel. The language is the channel's `detected_language`, which
/// Deepgram sends when it was asked to detect it, and otherwise `language`.
/// The duration is `metadata.duration`. Segments are read from
/// `results.utterances` when `detail` asks for segments or words, and words
/// from the alternative's `words` when it asks for words; each word is its
/// `punctuated_word`, or its `word` when there is none. A clip of silence
/// gives an empty transcript, which is a success.
///
/// # Errors
///
/// Returns an `InvalidResponse` error when the answer is not JSON, has no
/// channel or no alternative, or the alternative has no `transcript` string.
/// When `detail` asks for segments or words, a language, duration,
/// confidence, segment list or word list that is there and cannot be read is
/// an `InvalidResponse` error too; with [`SttDetail::Text`] it is left out.
pub(super) fn read(
    status: u16,
    body: &[u8],
    detail: SttDetail,
    language: Option<String>,
) -> Result<Transcript, ProviderError> {
    let no_transcript = || {
        invalid_response(
            status,
            "the provider's transcription answer has no channel with a transcript",
        )
    };
    let answer: Value = serde_json::from_slice(body).map_err(|_| no_transcript())?;
    let channel = answer
        .pointer("/results/channels/0")
        .ok_or_else(no_transcript)?;
    let alternative = channel
        .pointer("/alternatives/0")
        .ok_or_else(no_transcript)?;
    let Some(Value::String(text)) = alternative.get("transcript") else {
        return Err(no_transcript());
    };
    let reader = Reader { detail, status };
    let detected: Option<String> = reader.part(channel.get("detected_language"))?;
    let duration: Option<NotNegative> = reader.part(answer.pointer("/metadata/duration"))?;
    let confidence: Option<Score> = reader.part(alternative.get("confidence"))?;
    let (segments, words) = timings(&answer, alternative, reader)?;
    Ok(Transcript {
        text: text.clone(),
        language: detected
            .filter(|detected| !detected.trim().is_empty())
            .or(language),
        duration_seconds: duration.map(|NotNegative(seconds)| seconds),
        segments,
        words,
        confidence: confidence.map(|Score(score)| score),
        tokens: None,
        provider_requests: Vec::new(),
    })
}

/// The id Deepgram gave a transcription, `metadata.request_id` of its
/// answer; `None` when it has none.
pub(super) fn request_id(body: &[u8]) -> Option<String> {
    let answer: Value = serde_json::from_slice(body).ok()?;
    answer
        .pointer("/metadata/request_id")?
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

/// The segments and the words that `detail` asks for.
fn timings(
    answer: &Value,
    alternative: &Value,
    reader: Reader,
) -> Result<(Vec<Segment>, Vec<Word>), ProviderError> {
    let segments: Option<Vec<Utterance>> = match reader.detail {
        SttDetail::Text => None,
        SttDetail::Segments | SttDetail::Words | SttDetail::WordsAndSegments => {
            reader.part(answer.pointer("/results/utterances"))?
        }
    };
    let words: Option<Vec<TimedWord>> = match reader.detail {
        SttDetail::Text | SttDetail::Segments => None,
        SttDetail::Words | SttDetail::WordsAndSegments => reader.part(alternative.get("words"))?,
    };
    let segments = segments
        .unwrap_or_default()
        .into_iter()
        .map(|utterance| Segment {
            start: utterance.start,
            end: utterance.end,
            text: utterance.transcript,
            ..Segment::default()
        })
        .collect();
    let words = words
        .unwrap_or_default()
        .into_iter()
        .map(|timed| Word {
            start: timed.start,
            end: timed.end,
            word: timed.punctuated_word.unwrap_or(timed.word),
        })
        .collect();
    Ok((segments, words))
}

/// What the request asked for, which decides what becomes of a part of the
/// answer that cannot be read.
#[derive(Clone, Copy)]
struct Reader {
    detail: SttDetail,
    status: u16,
}

impl Reader {
    /// One optional part of the answer, `value`, as `T`. A missing or `null`
    /// part is `None`. A part that cannot be read is `None` too when the
    /// request asked for the text only, so a field the caller did not ask for
    /// does not cost the transcript. A list is read whole or not at all.
    ///
    /// # Errors
    ///
    /// Returns an `InvalidResponse` error when the part cannot be read and
    /// the request asked for segments or words: the caller then relies on
    /// what the answer says beyond its text.
    fn part<T: DeserializeOwned>(self, value: Option<&Value>) -> Result<Option<T>, ProviderError> {
        let Some(value) = value.filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        match T::deserialize(value) {
            Ok(read) => Ok(Some(read)),
            Err(_) if self.detail == SttDetail::Text => Ok(None),
            Err(_) => Err(invalid_response(
                self.status,
                "the provider's transcription answer holds a language, a duration, a \
                 confidence or timings that cannot be read",
            )),
        }
    }
}
