//! The `verbose_json` answer: OpenAI's verbose transcription, written from
//! what the provider gave and nothing else.

use serde_json::{Value, json};
use speakmux_core::speech::{Segment, Transcript};

/// The `verbose_json` body of `transcript`, with `segments` when `segments`
/// is true and `words` when `words` is.
///
/// Every field of OpenAI's shape is written. A field the provider gave no
/// value for is `null`: a missing `language` or `duration`, and a segment's
/// `seek`, `tokens`, `temperature`, `avg_logprob`, `compression_ratio` or
/// `no_speech_prob`. A segment's `id` is its place in the list, from 0. The
/// language is written as [`language`] says.
pub(super) fn body(transcript: &Transcript, segments: bool, words: bool) -> Value {
    let mut body = json!({
        "task": "transcribe",
        "language": transcript.language.as_deref().map(language),
        "duration": transcript.duration_seconds,
        "text": transcript.text,
    });
    if segments {
        let listed: Vec<Value> = transcript
            .segments
            .iter()
            .enumerate()
            .map(|(id, one)| segment(id, one))
            .collect();
        body["segments"] = Value::from(listed);
    }
    if words {
        let listed: Vec<Value> = transcript
            .words
            .iter()
            .map(|word| json!({ "word": word.word, "start": word.start, "end": word.end }))
            .collect();
        body["words"] = Value::from(listed);
    }
    body
}

/// One segment, with every field of OpenAI's shape.
fn segment(id: usize, segment: &Segment) -> Value {
    json!({
        "id": id,
        "seek": segment.seek,
        "start": segment.start,
        "end": segment.end,
        "text": segment.text,
        "tokens": segment.tokens,
        "temperature": segment.temperature,
        "avg_logprob": segment.avg_logprob,
        "compression_ratio": segment.compression_ratio,
        "no_speech_prob": segment.no_speech_prob,
    })
}

/// The language as OpenAI writes it. A provider that names the language in
/// full (`English`, `Haitian Creole`) is lower-cased (`english`), as OpenAI
/// writes names. A code is passed on as given (`en`, `pt-BR`): a code is at
/// most three characters, or holds a `-` or `_`; a name is longer and is
/// letters and spaces only.
fn language(given: &str) -> String {
    let is_name = given.chars().count() > 3
        && given
            .chars()
            .all(|character| character.is_alphabetic() || character == ' ');
    if is_name {
        given.to_lowercase()
    } else {
        given.to_owned()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::language;

    #[test]
    fn a_full_name_is_lower_cased_and_a_code_is_kept() {
        let cases = [
            ("English", "english"),
            ("Haitian Creole", "haitian creole"),
            ("english", "english"),
            ("en", "en"),
            ("yue", "yue"),
            ("EN", "EN"),
            ("pt-BR", "pt-BR"),
            ("zh_Hant", "zh_Hant"),
        ];
        for (given, written) in cases {
            assert_eq!(language(given), written, "{given}");
        }
    }
}
