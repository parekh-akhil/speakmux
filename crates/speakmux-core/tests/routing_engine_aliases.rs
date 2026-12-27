//! Voice aliases through the engine: one name becomes the voice of each
//! target, and a target it has no voice for is refused without a call.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;
mod routing_speaker;

use std::collections::BTreeMap;
use std::sync::Arc;

use routing_fake::{FULL, fail, id, ok, outcomes};
use routing_speaker::{Speaker, request, speaking};
use speakmux_core::config::{ChainKind, Config, Strategy, load};
use speakmux_core::routing::chain::{Chain, ModelInfo, Providers, build_direct};
use speakmux_core::routing::health::State;
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{ErrorKind, Refusal, TtsRequest, Voice};
use tokio::time::Instant;

/// Two entries, `a` and `b`, a chain over `a/v` and then `b/v`, and an alias
/// with a voice for both.
const FILE: &str = r#"
[providers.a]
kind = "openai_compatible"
base_url = "http://127.0.0.1:1/v1"
credentials = ["env:K1"]

[providers.b]
kind = "openai_compatible"
base_url = "http://127.0.0.1:1/v1"
credentials = ["env:K2"]

[server.auth]
enabled = false

[retry]
max_attempts = 2

[chains.speak]
kind = "tts"
deadline_ms = 60000

[[chains.speak.steps]]
targets = ["a/v", "b/v"]

[voices.aliases.narrator]
"a" = "wrong-model"
"a/v" = { default = "anna", hi = "asha", en-GB = "emma" }
"b" = "bob"

[voices.aliases.only_b]
"b" = "bob"
"#;

const LONG: &str = "Hello there. Good day. See you soon.";

fn config(more: &str) -> Config {
    load(&format!("{FILE}{more}"), "config.toml").unwrap()
}

fn built(a: &Arc<Speaker>, b: &Arc<Speaker>) -> Providers {
    Providers::new()
        .with("a", Strategy::Ordered, vec![speaking(a)])
        .with("b", Strategy::Ordered, vec![speaking(b)])
}

fn model(limits: Limits) -> ModelInfo {
    ModelInfo {
        id: "v".to_owned(),
        kind: ChainKind::Tts,
        limits,
    }
}

fn listed(id: &str) -> Vec<Voice> {
    vec![Voice {
        id: id.to_owned(),
        name: id.to_owned(),
        languages: Vec::new(),
    }]
}

fn chain(more: &str, providers: &Providers) -> Chain {
    Chain::from_config(&config(more), "speak", providers).unwrap()
}

fn in_voice(voice: &str) -> TtsRequest {
    TtsRequest {
        voice: voice.to_owned(),
        ..request("Hello there.")
    }
}

#[tokio::test(start_paused = true)]
async fn the_alias_becomes_the_voice_of_the_model_not_of_the_entry() {
    let (a, b) = (Speaker::new([ok()]), Speaker::new([]));
    let chain = chain("", &built(&a, &b));

    chain.synthesize(in_voice("narrator"), &FULL).await.unwrap();

    assert_eq!(a.voices_asked(), ["anna"]);
}

#[tokio::test(start_paused = true)]
async fn the_language_of_the_request_chooses_the_voice() {
    let cases = [
        (Some("hi"), "asha"),
        (Some("hi-IN"), "asha"),
        (Some("en-GB"), "emma"),
        (Some("en"), "anna"),
        (None, "anna"),
    ];
    for (language, expected) in cases {
        let (a, b) = (Speaker::new([ok()]), Speaker::new([]));
        let chain = chain("", &built(&a, &b));
        let asked = TtsRequest {
            language: language.map(str::to_owned),
            ..in_voice("narrator")
        };

        chain.synthesize(asked, &FULL).await.unwrap();

        assert_eq!(a.voices_asked(), [expected], "{language:?}");
    }
}

/// The first target fails at the provider after a retry, both calls in its
/// own voice, and the second target is asked for its own.
#[tokio::test(start_paused = true)]
async fn a_retry_keeps_the_voice_and_the_next_target_gets_its_own() {
    let failing = || fail(ErrorKind::Transport);
    let (a, b) = (Speaker::new([failing(), failing()]), Speaker::new([ok()]));
    let chain = chain("", &built(&a, &b));

    let routed = chain.synthesize(in_voice("narrator"), &FULL).await.unwrap();

    assert_eq!(routed.target.to_string(), "b/v");
    assert_eq!(a.voices_asked(), ["anna", "anna"]);
    assert_eq!(b.voices_asked(), ["bob"]);
}

#[tokio::test(start_paused = true)]
async fn every_key_of_a_target_gets_the_same_voice() {
    let (first, second) = (Speaker::new([fail(ErrorKind::Auth)]), Speaker::new([ok()]));
    let b = Speaker::new([]);
    let providers = built(&first, &b).with(
        "a",
        Strategy::Ordered,
        vec![speaking(&first), speaking(&second)],
    );

    let routed = chain("", &providers)
        .synthesize(in_voice("narrator"), &FULL)
        .await
        .unwrap();

    assert_eq!(routed.target.to_string(), "a/v#2");
    assert_eq!(first.voices_asked(), ["anna"]);
    assert_eq!(second.voices_asked(), ["anna"]);
}

#[tokio::test(start_paused = true)]
async fn every_piece_of_a_long_text_gets_the_voice_of_its_target() {
    let (a, b) = (
        Speaker::new([ok(), fail(ErrorKind::Auth)]),
        Speaker::new([ok(), ok(), ok()]),
    );
    let short = || {
        model(Limits {
            max_chars: Some(14),
            ..Limits::default()
        })
    };
    let providers = built(&a, &b)
        .with_model("a", short())
        .with_model("b", short());
    let chain = chain("", &providers);
    let long = TtsRequest {
        input: LONG.to_owned(),
        language: Some("hi".to_owned()),
        ..in_voice("narrator")
    };

    chain.synthesize(long, &FULL).await.unwrap();

    assert_eq!(a.voices_asked(), ["asha", "asha"]);
    assert_eq!(b.heard(), ["Hello there.", "Good day.", "See you soon."]);
    assert_eq!(b.voices_asked(), ["bob", "bob", "bob"]);
}

/// `a/v` lists no voices, so only the alias can refuse it. The refusal is no
/// failure of the target.
#[tokio::test(start_paused = true)]
async fn a_target_the_alias_has_no_voice_for_is_refused_and_the_next_answers() {
    let (a, b) = (Speaker::new([]), Speaker::new([ok()]));
    let chain = chain("", &built(&a, &b));

    let routed = chain.synthesize(in_voice("only_b"), &FULL).await.unwrap();

    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/v".to_owned(), "unsupported_capability"),
            ("b/v".to_owned(), "ok")
        ]
    );
    assert!(a.heard().is_empty());
    assert_eq!(b.voices_asked(), ["bob"]);
    assert_eq!(
        chain.state(&id("a", 0, "v"), Instant::now()),
        State::Available
    );
}

/// The refusal is the one of an unknown voice, follows `on_unsupported`, and
/// repeats neither the alias nor the text.
#[tokio::test(start_paused = true)]
async fn the_refusal_is_that_of_an_unknown_voice_and_follows_its_switch() {
    let (a, b) = (Speaker::new([]), Speaker::new([]));
    let chain = chain("\n[fallback]\non_unsupported = false\n", &built(&a, &b));

    let error = chain
        .synthesize(in_voice("only_b"), &FULL)
        .await
        .unwrap_err();

    let ChainError::Stopped { error: refused, .. } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(refused.kind(), ErrorKind::UnsupportedCapability);
    assert_eq!(refused.refusal(), Some(Refusal::UnknownVoice));
    for shown in [error.to_string(), format!("{error:?}")] {
        assert!(!shown.contains("only_b"), "{shown}");
        assert!(!shown.contains("Hello"), "{shown}");
    }
    assert!(b.heard().is_empty());
}

/// The language comes before the voice and the voice before the length.
#[tokio::test(start_paused = true)]
async fn a_missing_voice_is_refused_at_the_place_of_the_voice() {
    let cases = [
        ("hi", "unsupported_language"),
        ("en", "unsupported_capability"),
    ];
    for (language, code) in cases {
        let (a, b) = (Speaker::new([]), Speaker::new([ok()]));
        let providers = built(&a, &b).with_model(
            "a",
            model(Limits {
                max_chars: Some(3),
                languages: vec!["en".to_owned()],
                ..Limits::default()
            }),
        );
        let chain = chain("\n[chunking]\nenabled = false\n", &providers);
        let asked = TtsRequest {
            language: Some(language.to_owned()),
            ..in_voice("only_b")
        };

        let routed = chain.synthesize(asked, &FULL).await.unwrap();

        assert_eq!(routed.attempts[0].outcome, Err(code));
    }
}

/// The voice found, not the alias, is held to the target's list: a list with
/// the voice accepts it, and a list that has only the name of the alias
/// does not.
#[tokio::test(start_paused = true)]
async fn the_found_voice_is_checked_against_the_list_of_the_target() {
    let (a, b) = (Speaker::new([ok()]), Speaker::new([ok()]));
    let known = built(&a, &b).with_voices("a", "v", listed("anna"));
    let chain_known = chain("", &known);
    chain_known
        .synthesize(in_voice("narrator"), &FULL)
        .await
        .unwrap();
    assert_eq!(a.voices_asked(), ["anna"]);

    let unknown = built(&a, &b).with_voices("a", "v", listed("narrator"));
    let routed = chain("", &unknown)
        .synthesize(in_voice("narrator"), &FULL)
        .await
        .unwrap();
    assert_eq!(routed.attempts[0].outcome, Err("unsupported_capability"));
    assert_eq!(b.voices_asked(), ["bob"]);
}

/// `a/v` is set aside, so the request ends with the one try on a target that
/// is cooling down: it too gets its own voice.
#[tokio::test(start_paused = true)]
async fn the_try_when_all_targets_cool_down_keeps_the_voice() {
    let quota = || fail(ErrorKind::Quota);
    let (a, b) = (Speaker::new([quota(), ok()]), Speaker::new([quota()]));
    let chain = chain("", &built(&a, &b));
    let _ = chain.synthesize(in_voice("narrator"), &FULL).await;

    let routed = chain.synthesize(in_voice("narrator"), &FULL).await.unwrap();

    assert_eq!(routed.target.to_string(), "a/v");
    assert_eq!(a.voices_asked(), ["anna", "anna"]);
}

/// `b/v` is set aside and the alias has no voice for `a/v`, so `a/v` is
/// refused before a call, and the request ends with the one try on `b/v`,
/// which gets its own voice.
#[tokio::test(start_paused = true)]
async fn the_try_after_a_target_the_alias_cannot_speak_keeps_the_voice() {
    let (a, b) = (
        Speaker::new([]),
        Speaker::new([fail(ErrorKind::Quota), ok()]),
    );
    let chain = chain("", &built(&a, &b));
    let _ = chain.synthesize(in_voice("only_b"), &FULL).await;
    let cooling = chain.state(&id("b", 0, "v"), Instant::now());
    assert_ne!(cooling, State::Available);

    let routed = chain.synthesize(in_voice("only_b"), &FULL).await.unwrap();

    assert_eq!(routed.target.to_string(), "b/v");
    assert!(a.heard().is_empty());
    assert_eq!(b.voices_asked(), ["bob", "bob"]);
}

/// A provider's own voice is passed on, and an alias named like one wins.
#[tokio::test(start_paused = true)]
async fn an_alias_wins_over_a_real_voice_and_other_names_are_passed_on() {
    let alias = "\n[voices.aliases.alloy]\n\"a\" = \"anna\"\n";
    let cases = [("alloy", "anna"), ("Alloy", "Alloy"), ("zoe", "zoe")];
    for (asked, sent) in cases {
        let (a, b) = (Speaker::new([ok()]), Speaker::new([]));
        chain(alias, &built(&a, &b))
            .synthesize(in_voice(asked), &FULL)
            .await
            .unwrap();
        assert_eq!(a.voices_asked(), [sent]);
    }
}

#[tokio::test(start_paused = true)]
async fn with_aliases_off_the_name_is_sent_as_written() {
    for name in ["narrator", "only_b"] {
        let (a, b) = (Speaker::new([ok()]), Speaker::new([]));
        let chain = chain("\n[voices]\nenabled = false\n", &built(&a, &b));
        chain.synthesize(in_voice(name), &FULL).await.unwrap();
        assert_eq!(a.voices_asked(), [name]);
        assert!(chain.aliases().is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn a_model_named_directly_has_aliases_too() {
    let (a, b) = (Speaker::new([ok()]), Speaker::new([]));
    let models = BTreeMap::from([("a".to_owned(), vec![model(Limits::default())])]);
    let direct = build_direct(&config(""), &built(&a, &b), &models).unwrap();
    let chain = direct["a/v"].get(ChainKind::Tts).unwrap();

    chain.synthesize(in_voice("narrator"), &FULL).await.unwrap();
    let error = chain
        .synthesize(in_voice("only_b"), &FULL)
        .await
        .unwrap_err();

    assert_eq!(a.voices_asked(), ["anna"]);
    assert!(matches!(error, ChainError::Refused { .. }), "{error:?}");
    assert_eq!(error.code(), "unsupported_capability");
    assert_eq!(chain.aliases(), ["narrator"]);
}

/// The aliases of a chain are those with a voice on any of its targets, and
/// its `Debug` output names none of them.
#[test]
fn a_chain_says_which_aliases_have_a_voice_on_its_targets() {
    let nobody = Speaker::new([]);
    let chain = chain("", &built(&nobody, &nobody));
    assert_eq!(chain.aliases(), ["narrator", "only_b"]);
    let shown = format!("{chain:?}");
    assert!(!shown.contains("narrator"), "{shown}");
    // With its quotes, since "Kannada" has it too.
    assert!(!shown.contains("\"anna\""), "{shown}");
}
