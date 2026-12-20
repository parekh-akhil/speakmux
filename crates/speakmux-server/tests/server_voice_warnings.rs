//! The warnings at the start of the server: a voice an alias names for a
//! target that the provider does not list for it. They are lines of the log;
//! the start goes on, and nothing secret is in them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_capture;
mod server_common;
mod server_heard;
mod server_replay;

use serde_json::json;
use server_capture::{Captured, capture};
use server_heard::{Heard, chain, start, voices};
use speakmux_core::config::{HIDDEN_NAME, HIDDEN_VOICE};

const SECRET: &str = "sk-zq-voice-marker-0123456789";

const SPEAK: &str = "speak";

/// The lines of the log that warn.
fn warnings(captured: &Captured) -> Vec<String> {
    let lines = captured.lines();
    lines
        .into_iter()
        .filter(|line| line.contains("WARN"))
        .collect()
}

/// The text of the warning on `voice`, as written, of the alias `alias`, as
/// written, for `target`.
fn warning(alias: &str, voice: &str, target: &str) -> String {
    format!(
        "the voice alias {alias} has the voice {voice} for the target `{target}`, which the \
         provider does not list for that model: the target will refuse a request that is asked \
         for it"
    )
}

/// Whether each line of `found` ends with the warning of the same place in
/// `expected`, and there are as many.
fn are(found: &[String], expected: &[String]) -> bool {
    found.len() == expected.len()
        && found
            .iter()
            .zip(expected)
            .all(|(line, text)| line.ends_with(text.as_str()))
}

/// A gateway over the entry `a` that offers `anna` and `boris`, with the
/// chain `speak` on `a/m` and `aliases` written after it, and the warnings
/// of its start.
async fn started(heard: &Heard, aliases: &str) -> (server_common::Running, Vec<String>) {
    let rest = format!("{}{aliases}", chain(SPEAK, "tts", &["a/m"], ""));
    let (captured, _guard) = capture();
    let gateway = start(&[("a", heard)], &rest).await;
    let found = warnings(&captured);
    (gateway, found)
}

#[tokio::test]
async fn a_voice_the_provider_does_not_list_is_one_warning_and_the_start_goes_on() {
    let heard = Heard::offers(&["anna", "boris"]);
    let aliases = "[voices.aliases.narrator]\na = { default = \"anna\", hi = \"zed\" }\n\n\
                   [voices.aliases.fine]\n\"a/m\" = \"boris\"\n";

    let (gateway, found) = started(&heard, aliases).await;

    let expected = [warning("`narrator`", "`zed`", "a/m")];
    assert!(are(&found, &expected), "{found:#?}");
    assert_eq!(
        voices(&gateway, SPEAK).await["aliases"],
        json!(["fine", "narrator"]),
        "the server serves"
    );
    gateway.stop().await.unwrap();
}

/// Each voice of an alias is judged: the default one, and each for a
/// language. A voice that comes twice is one warning, and so is a target
/// that a chain and a direct model both are.
#[tokio::test]
async fn each_voice_of_an_alias_is_named_once_for_each_target() {
    let heard = Heard::offers(&["anna"]);
    let aliases =
        "[voices.aliases.narrator]\na = { default = \"zed\", hi = \"zed\", ar = \"yan\" }\n";

    let (gateway, found) = started(&heard, aliases).await;

    let expected = [
        warning("`narrator`", "`yan`", "a/m"),
        warning("`narrator`", "`zed`", "a/m"),
    ];
    assert!(are(&found, &expected), "{found:#?}");
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn no_warning_for_an_empty_list_an_alias_that_is_off_or_a_target_nothing_uses() {
    let none = Heard::default();
    let some = Heard::offers(&["anna"]);
    let wrong = "[voices.aliases.narrator]\na = \"zed\"\n";
    let unused = "[voices.aliases.narrator]\n\"a/other\" = \"zed\"\n";
    let off = format!("[voices]\nenabled = false\n\n{wrong}");

    let (empty, first) = started(&none, wrong).await;
    let (away, second) = started(&some, &off).await;
    let (elsewhere, third) = started(&some, unused).await;

    for found in [first, second, third] {
        assert_eq!(found, Vec::<String>::new());
    }
    for gateway in [empty, away, elsewhere] {
        gateway.stop().await.unwrap();
    }
}

/// A model named directly is a target too, although no chain has it, but
/// only for a key of the alias that names that model: a key of the entry is
/// not held against every model a request may name.
#[tokio::test]
async fn a_model_named_directly_is_checked_against_a_key_that_names_it() {
    let heard = Heard::offers(&["anna"]);
    let aliases = "[voices.aliases.narrator]\n\"a/m\" = \"zed\"\n\n\
                   [voices.aliases.wide]\na = \"yan\"\n";
    let (captured, _guard) = capture();

    let gateway = start(&[("a", &heard)], aliases).await;

    let found = warnings(&captured);
    let expected = [warning("`narrator`", "`zed`", "a/m")];
    assert!(are(&found, &expected), "{found:#?}");
    gateway.stop().await.unwrap();
}

/// An entry of several keys is asked for its voices under the first, and a
/// missing voice is one warning.
#[tokio::test]
async fn an_entry_of_several_keys_gives_one_warning() {
    let heard = Heard::offers(&["anna"]).with_keys(3);

    let (gateway, found) = started(&heard, "[voices.aliases.narrator]\na = \"zed\"\n").await;

    let expected = [warning("`narrator`", "`zed`", "a/m")];
    assert!(are(&found, &expected), "{found:#?}");
    gateway.stop().await.unwrap();
}

/// A key of the entry is judged against the list of each model of a chain:
/// the model that lists the voice gives no warning.
#[tokio::test]
async fn a_key_of_the_entry_is_judged_against_each_model_of_a_chain() {
    let heard = Heard::offers_by_model(&[("n", &["anna"]), ("o", &["boris"])]);
    let rest = format!(
        "{}[voices.aliases.narrator]\na = \"anna\"\n",
        chain(SPEAK, "tts", &["a/n", "a/o"], "")
    );
    let (captured, _guard) = capture();

    let gateway = start(&[("a", &heard)], &rest).await;

    let found = warnings(&captured);
    let expected = [warning("`narrator`", "`anna`", "a/o")];
    assert!(are(&found, &expected), "{found:#?}");
    gateway.stop().await.unwrap();
}

/// An alias with no voice for a target says nothing of it, and a chain of
/// speech to text has no voices.
#[tokio::test]
async fn no_warning_for_a_target_the_alias_has_no_voice_for_or_a_transcription_chain() {
    let heard = Heard::offers(&["anna"]);
    let other = format!(
        "{}[voices.aliases.narrator]\nb = \"zed\"\n",
        chain(SPEAK, "tts", &["a/m"], "")
    );
    let listen = format!(
        "{}[voices.aliases.narrator]\na = \"zed\"\n",
        chain("listen", "stt", &["a/m"], "")
    );
    let (captured, _guard) = capture();

    let elsewhere = start(&[("a", &heard), ("b", &heard)], &other).await;
    let transcribed = start(&[("a", &heard)], &listen).await;

    assert_eq!(warnings(&captured), Vec::<String>::new());
    for gateway in [elsewhere, transcribed] {
        gateway.stop().await.unwrap();
    }
}

/// A voice that may be a secret, and the name of such an alias, are not
/// printed. The entry is named as written.
#[tokio::test]
async fn a_voice_or_a_name_that_may_be_a_secret_is_not_in_the_warning() {
    let heard = Heard::offers(&["anna"]);
    let long = "a".repeat(40);
    let aliases = format!("[voices.aliases.{long}]\na = \"{SECRET}\"\n");

    let (gateway, found) = started(&heard, &aliases).await;

    let expected = [warning(HIDDEN_NAME, HIDDEN_VOICE, "a/m")];
    assert!(are(&found, &expected), "{found:#?}");
    assert!(!found[0].contains(SECRET) && !found[0].contains(&long));
    gateway.stop().await.unwrap();
}
