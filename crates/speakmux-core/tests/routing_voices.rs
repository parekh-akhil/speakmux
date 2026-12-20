//! The voice of a request for one target: the part alone, without an engine.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::{TargetRef, VoicesConfig, load};
use speakmux_core::routing::voices::{names_with_a_voice, voice_for};

const FILE: &str = r#"
[providers.groq]
credentials = ["env:K1"]

[providers.mine]
kind = "openai_compatible"
base_url = "http://127.0.0.1:1/v1"
credentials = ["env:K2"]

[providers.other]
kind = "openai_compatible"
base_url = "http://127.0.0.1:1/v1"
credentials = ["env:K3"]

[server.auth]
enabled = false

[voices.aliases.narrator]
"groq" = "hannah"
"groq/org/english" = "troy"
"mine" = { default = "anna", hi = "asha", en-GB = "emma" }

[voices.aliases.alloy]
"mine" = "anna"
"#;

fn config() -> VoicesConfig {
    load(FILE, "config.toml").unwrap().voices
}

fn off() -> VoicesConfig {
    VoicesConfig {
        enabled: false,
        ..config()
    }
}

fn target(written: &str) -> TargetRef {
    TargetRef::parse(written).unwrap()
}

#[test]
fn the_voice_of_the_model_comes_before_that_of_the_entry() {
    let config = config();
    let voice = |at: &str| voice_for(&config, "narrator", &target(at), None);
    assert_eq!(voice("groq/org/english"), Some("troy"));
    assert_eq!(voice("groq/org/arabic"), Some("hannah"));
}

#[test]
fn the_voice_follows_the_language_then_the_default() {
    let config = config();
    let cases = [
        (Some("hi"), "asha"),
        (Some("HI"), "asha"),
        (Some("hi-IN"), "asha"),
        (Some("en-gb"), "emma"),
        // `en` does not find `en-GB`, and neither does `en-US`.
        (Some("en"), "anna"),
        (Some("en-US"), "anna"),
        (Some("fr"), "anna"),
        (Some(""), "anna"),
        (None, "anna"),
    ];
    for (language, expected) in cases {
        let found = voice_for(&config, "narrator", &target("mine/v"), language);
        assert_eq!(found, Some(expected), "{language:?}");
    }
}

#[test]
fn an_alias_without_an_entry_for_the_target_has_no_voice() {
    let config = config();
    assert_eq!(
        voice_for(&config, "narrator", &target("other/v"), Some("hi")),
        None
    );
    assert_eq!(voice_for(&config, "alloy", &target("groq/v"), None), None);
}

#[test]
fn a_name_that_is_no_alias_is_passed_on_as_written() {
    let config = config();
    for name in ["troy", "Narrator", "narrator ", ""] {
        let found = voice_for(&config, name, &target("other/v"), Some("hi"));
        assert_eq!(found, Some(name));
    }
}

#[test]
fn no_name_is_an_alias_when_the_part_is_off() {
    let off = off();
    for at in ["groq/org/english", "mine/v", "other/v"] {
        let found = voice_for(&off, "narrator", &target(at), Some("hi"));
        assert_eq!(found, Some("narrator"), "{at}");
    }
}

#[test]
fn the_aliases_with_a_voice_are_those_of_any_of_the_targets_in_order() {
    let config = config();
    let names = |config: &VoicesConfig, at: &[&str]| -> Vec<String> {
        let targets: Vec<_> = at.iter().map(|written| target(written)).collect();
        names_with_a_voice(config, &targets.iter().collect::<Vec<_>>())
            .into_iter()
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        names(&config, &["other/v", "mine/v"]),
        ["alloy", "narrator"]
    );
    assert_eq!(names(&config, &["groq/v"]), ["narrator"]);
    assert!(names(&config, &["other/v"]).is_empty());
    assert!(names(&config, &[]).is_empty());
    assert!(names(&off(), &["mine/v"]).is_empty());
}
