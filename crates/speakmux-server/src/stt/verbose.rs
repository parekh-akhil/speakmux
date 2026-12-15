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
/// writes names. A code is passed on as given (`en`, `EN`, `yue`, `pt-BR`).
/// A name is letters and spaces only, and either longer than a code's three
/// letters or three letters of which only the first is a capital (`Lao`).
fn language(given: &str) -> String {
    let letters: Vec<char> = given.chars().collect();
    let long_enough = match letters.as_slice() {
        [first, rest @ ..] if rest.len() == 2 => {
            first.is_uppercase() && rest.iter().all(|letter| letter.is_lowercase())
        }
        _ => letters.len() > 3,
    };
    let is_name = long_enough
        && letters
            .iter()
            .all(|letter| letter.is_alphabetic() || *letter == ' ');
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
            ("Lao", "lao"),
            ("LAO", "LAO"),
            ("pt-BR", "pt-BR"),
            ("pt-br", "pt-br"),
            ("zh-hant", "zh-hant"),
            ("zh_Hant", "zh_Hant"),
        ];
        for (given, written) in cases {
            assert_eq!(language(given), written, "{given}");
        }
    }
}
