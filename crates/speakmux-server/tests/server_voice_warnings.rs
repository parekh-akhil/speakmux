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

const SECRET: &str = "sk-zq-voice-marker-0123456789";
const HIDDEN_VOICE: &str = "(a voice not shown because it may be a secret)";

const SPEAK: &str = "speak";

/// The lines of the log that warn.
fn warnings(captured: &Captured) -> Vec<String> {
    let lines = captured.lines();
    lines
        .into_iter()
        .filter(|line| line.contains("WARN"))
        .collect()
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

    assert_eq!(found.len(), 1, "{found:#?}");
    let line = &found[0];
    for part in ["`narrator`", "`zed`", "`a/m`"] {
        assert!(line.contains(part), "{part} in {line}");
    }
    assert!(!line.contains("anna") && !line.contains("fine"), "{line}");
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

    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(
        found[0].contains("`yan`") && found[1].contains("`zed`"),
        "{found:#?}"
    );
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

/// A model named directly is a target too: it is warned of although no chain
/// has it.
#[tokio::test]
async fn a_model_named_directly_is_a_target_too() {
    let heard = Heard::offers(&["anna"]);
    let aliases = "[voices.aliases.narrator]\na = \"zed\"\n";
    let (captured, _guard) = capture();

    let gateway = start(&[("a", &heard)], aliases).await;

    let found = warnings(&captured);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("`a/m`"), "{}", found[0]);
    gateway.stop().await.unwrap();
}

/// A voice that may be a secret, and the name of such an alias, are not
/// printed.
#[tokio::test]
async fn a_voice_or_a_name_that_may_be_a_secret_is_not_in_the_warning() {
    let heard = Heard::offers(&["anna"]);
    let long = "a".repeat(40);
    let aliases = format!("[voices.aliases.{long}]\na = \"{SECRET}\"\n");

    let (gateway, found) = started(&heard, &aliases).await;

    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains(HIDDEN_VOICE), "{}", found[0]);
    assert!(
        !found[0].contains(SECRET) && !found[0].contains(&long),
        "{}",
        found[0]
    );
    gateway.stop().await.unwrap();
}
