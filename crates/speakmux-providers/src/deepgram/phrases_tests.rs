//! Phrases read from Deepgram's messages, in the shapes of its pages. The
//! clock is paused where a test is about time.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};

use super::*;

/// `Results` for the stretch from `start` to `end` seconds.
fn stretch(text: &str, start: f64, end: f64) -> Value {
    json!({
        "type": "Results",
        "channel_index": [0, 1],
        "start": start,
        "duration": end - start,
        "is_final": false,
        "speech_final": false,
        "from_finalize": false,
        "channel": { "alternatives": [{ "transcript": text, "confidence": 0.9, "words": [] }] },
    })
}

/// The same with these fields true.
fn with(mut results: Value, fields: &[&str]) -> Value {
    for field in fields {
        results[*field] = json!(true);
    }
    results
}

fn settled(text: &str, start: f64, end: f64) -> Value {
    with(stretch(text, start, end), &["is_final"])
}

/// What is said of `messages`, each event in short: `~` for words that may
/// change, `+` for settled ones, `.` for a phrase and `!` for one that was
/// ended by the client.
fn said(phrases: &mut Phrases, messages: &[Value]) -> Vec<String> {
    for message in messages {
        phrases.read(message.to_string().as_bytes()).unwrap();
    }
    std::iter::from_fn(|| phrases.next())
        .map(|event| match event {
            LiveEvent::SpeechStarted { at } => format!("started {at}"),
            LiveEvent::Partial { text } => format!("~{text}"),
            LiveEvent::Settled { text } => format!("+{text}"),
            LiveEvent::Phrase(phrase) if phrase.committed => format!("!{}", phrase.text),
            LiveEvent::Phrase(phrase) => format!(".{}", phrase.text),
        })
        .collect()
}

fn in_english() -> Phrases {
    Phrases::new(Some("en".to_owned()))
}

#[tokio::test]
async fn a_phrase_settled_in_three_parts_is_said_once_in_whole() {
    let mut phrases = in_english();
    let messages = [
        json!({ "type": "SpeechStarted", "channel": [0, 1], "timestamp": 0.4 }),
        stretch("the wea", 0.0, 1.0),
        settled("The weather", 0.0, 2.0),
        stretch("in ahmed", 2.0, 3.0),
        settled("in Ahmedabad", 2.0, 4.0),
        with(settled("is hot.", 4.0, 5.0), &["speech_final"]),
        json!({ "type": "UtteranceEnd", "channel": [0, 1], "last_word_end": 5.0 }),
        json!({ "type": "Metadata", "request_id": "zq" }),
    ];

    assert_eq!(
        said(&mut phrases, &messages),
        [
            "started 0.4",
            "~the wea",
            "+The weather",
            "~The weather in ahmed",
            "+ in Ahmedabad",
            "+ is hot.",
            ".The weather in Ahmedabad is hot.",
        ]
    );
}

/// Over noise there is no `speech_final`, and silence has no words.
#[tokio::test]
async fn an_utterance_end_ends_a_phrase_and_silence_makes_none() {
    let mut phrases = in_english();
    let messages = [
        settled("Hello.", 0.0, 1.0),
        json!({ "type": "UtteranceEnd", "last_word_end": 0.9 }),
        with(settled("", 1.0, 3.0), &["speech_final"]),
        json!({ "type": "UtteranceEnd", "last_word_end": 0.9 }),
    ];
    assert_eq!(said(&mut phrases, &messages), ["+Hello.", ".Hello."]);
}

#[tokio::test]
async fn a_finalize_ends_the_phrase_with_its_last_words() {
    let mut phrases = in_english();
    phrases.end_at(2.0);
    let messages = [
        // Settled by a pause while the answer to the end is on its way.
        with(settled("One", 0.0, 1.0), &["speech_final"]),
        with(settled("two.", 1.0, 1.98), &["from_finalize"]),
        with(settled("Three.", 1.98, 3.0), &["speech_final"]),
    ];
    assert_eq!(
        said(&mut phrases, &messages),
        ["+One", "+ two.", "!One two.", "+Three.", ".Three."]
    );
}

/// Deepgram does not answer every `Finalize`: words about later audio, or
/// none for a while, say that the phrase is over.
#[tokio::test(start_paused = true)]
async fn a_phrase_ends_without_an_answer_to_its_finalize() {
    let mut phrases = in_english();
    said(&mut phrases, &[settled("One.", 0.0, 1.0)]);
    phrases.end_at(1.0);
    let later = said(&mut phrases, &[stretch("Two", 1.0, 2.0)]);
    assert_eq!(later, ["!One.", "~Two"]);
    assert_eq!(phrases.quiet_at(), None);

    phrases.end_at(2.0);
    let quiet_at = phrases.quiet_at().unwrap();
    assert_eq!(quiet_at, Instant::now() + QUIET);
    tokio::time::advance(Duration::from_secs(1)).await;
    said(&mut phrases, &[settled("Two.", 1.0, 1.9)]);
    assert!(phrases.quiet_at().unwrap() > quiet_at, "a message came");
    phrases.quiet();
    assert_eq!(said(&mut phrases, &[]), ["!Two."]);

    // The answer comes after all, and is not taken for the next end.
    phrases.end_at(5.0);
    let late = with(settled("", 1.9, 2.0), &["from_finalize"]);
    assert_eq!(said(&mut phrases, &[late]), Vec::<String>::new());
    let own = with(settled("Three.", 2.0, 5.0), &["from_finalize"]);
    assert_eq!(said(&mut phrases, &[own]), ["+Three.", "!Three."]);
}

/// The first of two ends was not answered: the words after it are those of
/// the second.
#[tokio::test]
async fn an_answer_to_a_later_finalize_ends_the_earlier_phrase_first() {
    let mut phrases = in_english();
    said(&mut phrases, &[settled("One.", 0.0, 1.0)]);
    phrases.end_at(1.0);
    phrases.end_at(2.0);
    let second = with(settled("Two.", 1.0, 2.0), &["from_finalize"]);
    assert_eq!(said(&mut phrases, &[second]), ["!One.", "+Two.", "!Two."]);
}

#[tokio::test]
async fn at_the_end_every_phrase_gets_its_words() {
    let mut phrases = in_english();
    said(&mut phrases, &[settled("One.", 0.0, 1.0)]);
    phrases.end_at(1.0);
    phrases.finish();
    assert_eq!(said(&mut phrases, &[]), ["!One."]);

    said(&mut phrases, &[settled("Two.", 1.0, 2.0)]);
    phrases.finish();
    assert_eq!(said(&mut phrases, &[]), [".Two."]);
    phrases.finish();
    assert_eq!(said(&mut phrases, &[]), Vec::<String>::new());
}

#[tokio::test]
async fn words_carry_their_times_and_the_language_that_was_heard() {
    let mut results = with(settled("Namaste.", 0.0, 1.0), &["speech_final"]);
    results["channel"]["alternatives"][0]["words"] = json!([
        { "word": "namaste", "punctuated_word": "Namaste.", "start": 0.2, "end": 0.7,
          "confidence": 0.9, "language": "hi" }
    ]);
    results["channel"]["alternatives"][0]["languages"] = json!(["hi", "en"]);
    let mut phrases = Phrases::new(None);
    phrases.read(results.to_string().as_bytes()).unwrap();
    phrases.next().unwrap();

    let Some(LiveEvent::Phrase(phrase)) = phrases.next() else {
        panic!("no phrase");
    };

    assert_eq!(phrase.language.as_deref(), Some("hi"));
    assert_eq!(phrase.words[0].word, "Namaste.");
    assert_eq!((phrase.words[0].start, phrase.words[0].end), (0.2, 0.7));
}

#[tokio::test]
async fn languages_without_spaces_are_put_together_without_them() {
    let mut phrases = Phrases::new(Some("ja".to_owned()));
    let messages = [
        settled("こんにちは", 0.0, 1.0),
        with(settled("世界", 1.0, 2.0), &["speech_final"]),
    ];
    let events = said(&mut phrases, &messages);
    assert_eq!(events.last().unwrap(), ".こんにちは世界");
}

#[tokio::test]
async fn what_cannot_be_read_and_an_error_break_the_session() {
    for (message, kind) in [
        ("zq-not-json", ErrorKind::InvalidResponse),
        (r#"{"type":"Results"}"#, ErrorKind::InvalidResponse),
        (
            r#"{"type":"Error","description":"zq-text","message":"zq"}"#,
            ErrorKind::Upstream,
        ),
    ] {
        let error = in_english().read(message.as_bytes()).unwrap_err();
        assert_eq!(error.kind(), kind, "{message}");
        assert!(!error.to_string().contains("zq"), "{error}");
    }
}
