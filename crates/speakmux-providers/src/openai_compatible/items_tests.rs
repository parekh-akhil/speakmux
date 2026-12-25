//! Phrases read from OpenAI's messages, in the shapes of its reference. The
//! clock is paused where a test is about time.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};

use super::*;

const PREFIX: &str = "conversation.item.input_audio_transcription.";

fn items() -> Items {
    Items::new(None, Credential::new("zq-key".to_owned()))
}

fn committed(id: &str) -> Value {
    json!({ "type": "input_audio_buffer.committed", "event_id": "e", "item_id": id,
            "previous_item_id": null })
}

fn delta(id: &str, text: &str) -> Value {
    json!({ "type": format!("{PREFIX}delta"), "event_id": "e", "item_id": id,
            "content_index": 0, "delta": text })
}

fn completed(id: &str, text: &str) -> Value {
    json!({ "type": format!("{PREFIX}completed"), "event_id": "e", "item_id": id,
            "content_index": 0, "transcript": text,
            "usage": { "type": "duration", "seconds": 2 } })
}

/// What is said after `messages`, each event in short: `~` for words that
/// may change, `+` for settled ones, `.` for a phrase and `!` for one that
/// was ended by the client.
fn said(items: &mut Items, messages: &[Value]) -> Vec<String> {
    for message in messages {
        items.read(message.to_string().as_bytes()).unwrap();
    }
    std::iter::from_fn(|| items.next())
        .map(|event| match event {
            LiveEvent::SpeechStarted { at } => format!("started {at}"),
            LiveEvent::Partial { text } => format!("~{text}"),
            LiveEvent::Settled { text } => format!("+{text}"),
            LiveEvent::Phrase(phrase) if phrase.committed => format!("!{}", phrase.text),
            LiveEvent::Phrase(phrase) => format!(".{}", phrase.text),
        })
        .collect()
}

#[tokio::test]
async fn words_come_early_and_the_final_ones_replace_them() {
    let mut items = items();

    let early = said(&mut items, &[delta("a", "It will"), delta("a", " reign")]);
    assert_eq!(early, ["~It will", "~It will reign"]);
    items.end_at(1.0);
    let rest = [
        committed("a"),
        delta("a", " today"),
        completed("a", "It will rain today."),
    ];
    assert_eq!(
        said(&mut items, &rest),
        [
            "~It will reign today",
            "+It will rain today.",
            "!It will rain today."
        ]
    );
    assert!(!items.is_over());
    items.finishing(false);
    assert!(items.is_over());
}

/// OpenAI's guide says that the last events of two phrases may come in any
/// order.
#[tokio::test]
async fn phrases_answered_out_of_order_are_said_in_order() {
    let mut items = items();
    items.end_at(1.0);
    items.end_at(1.0);

    let first = [
        committed("a"),
        committed("b"),
        delta("b", "tw"),
        completed("b", "two"),
    ];
    assert!(said(&mut items, &first).is_empty());
    assert_eq!(
        said(&mut items, &[completed("a", "one")]),
        ["+one", "!one", "+two", "!two"]
    );
}

#[tokio::test]
async fn the_early_words_of_a_later_phrase_wait_for_their_turn() {
    let mut items = items();
    items.end_at(1.0);

    let messages = [committed("a"), delta("b", "two"), completed("a", "one")];
    assert_eq!(said(&mut items, &messages), ["+one", "!one", "~two"]);
}

#[tokio::test]
async fn a_phrase_without_audio_is_answered_in_its_turn() {
    let mut items = items();
    items.end_at(1.0);
    items.end_at(0.0);
    assert!(said(&mut items, &[]).is_empty());

    let messages = [committed("a"), completed("a", "one")];
    assert_eq!(said(&mut items, &messages), ["+one", "!one", "!"]);
}

#[tokio::test]
async fn the_language_found_is_kept_unless_one_was_asked_for() {
    let mut answer = completed("a", "bonjour");
    answer["languages"] = json!([{ "code": "fr" }]);
    for (asked, language) in [(None, "fr"), (Some("en"), "en")] {
        let mut items = Items::new(
            asked.map(str::to_owned),
            Credential::new("zq-key".to_owned()),
        );
        items.end_at(1.0);
        items.read(answer.to_string().as_bytes()).unwrap();
        let events: Vec<LiveEvent> = std::iter::from_fn(|| items.next()).collect();
        let Some(LiveEvent::Phrase(phrase)) = events.last() else {
            panic!("no phrase");
        };
        assert_eq!(phrase.language.as_deref(), Some(language));
    }
}

#[tokio::test(start_paused = true)]
async fn a_phrase_that_gets_no_final_words_keeps_its_early_ones() {
    let mut items = items();
    items.end_at(1.0);
    assert_eq!(
        said(&mut items, &[committed("a"), delta("a", "one")]),
        ["~one"]
    );
    let quiet = items.quiet_at().unwrap();
    assert_eq!(quiet - Instant::now(), QUIET);

    items.quiet();
    assert_eq!(said(&mut items, &[]), ["+one", "!one"]);
    assert_eq!(items.quiet_at(), None);
    let late = [completed("a", "One."), delta("b", "two")];
    assert_eq!(said(&mut items, &late), ["~two"]);
}

#[tokio::test]
async fn a_phrase_openai_never_named_does_not_take_the_words_of_the_next() {
    let mut items = items();
    items.end_at(1.0);
    items.quiet();
    assert_eq!(said(&mut items, &[]), ["!"]);

    items.end_at(1.0);
    let messages = [
        committed("a"),
        completed("a", "late"),
        committed("b"),
        completed("b", "two"),
    ];
    assert_eq!(said(&mut items, &messages), ["+two", "!two"]);
}

#[tokio::test]
async fn an_error_breaks_the_session_with_its_kind_and_without_the_key() {
    let cases = [
        ("invalid_request_error", "invalid_api_key", ErrorKind::Auth),
        (
            "invalid_request_error",
            "invalid_value",
            ErrorKind::InvalidRequest,
        ),
        ("requests", "rate_limit_exceeded", ErrorKind::Quota),
        (
            "invalid_request_error",
            "session_expired",
            ErrorKind::Upstream,
        ),
        ("server_error", "", ErrorKind::Upstream),
    ];
    for (kind, code, expected) in cases {
        let error = json!({ "type": kind, "code": code, "message": "bad key zq-key" });
        for name in ["error".to_owned(), format!("{PREFIX}failed")] {
            let message = json!({ "type": name, "item_id": "a", "error": error });
            let error = items().read(message.to_string().as_bytes()).unwrap_err();
            assert_eq!(error.kind(), expected, "{kind} {code}");
            assert!(!error.to_string().contains("zq-key"));
        }
    }
    assert_eq!(
        items().read(b"[]").unwrap_err().kind(),
        ErrorKind::InvalidResponse
    );
}
