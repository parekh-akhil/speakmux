//! Keys a section of a configuration file does not know, the deadline of a
//! step against that of its chain, and the list of every kind of error.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::time::Duration;

use config_common::{CHAIN_BODY, STEP, chain, errors, single};
use speakmux_core::config::{ConfigErrorKind, load};

#[test]
fn unknown_key_in_each_gateway_section() {
    for (section, allowed) in [
        ("fallback", "on_auth"),
        ("health", "failure_threshold"),
        ("latency", "explore_one_in"),
    ] {
        let error = single(
            &format!("[{section}]\nextra = 1\n"),
            ConfigErrorKind::UnknownKey,
            2,
        );
        assert!(error.message.contains("`extra`"), "{error}");
        assert!(error.message.contains(allowed), "{error}");
    }
}

#[test]
fn unknown_key_in_each_override_of_a_chain() {
    for (section, allowed) in [
        ("fallback", "on_auth"),
        ("health", "failure_threshold"),
        ("latency", "explore_one_in"),
    ] {
        let text = format!(
            "{}[chains.c.{section}]\nextra = 1\n",
            chain(CHAIN_BODY, STEP)
        );
        let error = single(&text, ConfigErrorKind::UnknownKey, 9);
        assert!(error.message.contains("`extra`"), "{error}");
        assert!(error.message.contains(allowed), "{error}");
    }
}

#[test]
fn a_step_without_a_deadline_has_the_chain_deadline() {
    let text = format!(
        "{}[[chains.c.steps]]\ntargets = [\"groq/other\"]\ndeadline_ms = 400\n",
        chain(CHAIN_BODY, STEP)
    );
    let config = load(&text, "config.toml").unwrap();
    let chain = &config.chains["c"];

    assert_eq!(chain.steps[0].deadline(), None);
    assert_eq!(chain.steps[0].deadline_or(chain), Duration::from_secs(1));
    assert_eq!(
        chain.steps[1].deadline_or(chain),
        Duration::from_millis(400)
    );
}

/// A file cannot give a step more time than its chain, but a value built in
/// code can. The rule holds for it too: a step never has more than its
/// chain.
#[test]
fn a_step_deadline_is_never_above_the_chain_deadline() {
    let text = format!(
        "{}[[chains.c.steps]]\ntargets = [\"groq/other\"]\ndeadline_ms = 400\n",
        chain(CHAIN_BODY, STEP)
    );
    let config = load(&text, "config.toml").unwrap();
    let chain = &config.chains["c"];
    let mut step = chain.steps[1].clone();

    for (own, expected) in [
        (999, 999),
        (1_000, 1_000),
        (1_001, 1_000),
        (u64::MAX, 1_000),
    ] {
        step.deadline_ms = Some(own);
        assert_eq!(step.deadline_or(chain), Duration::from_millis(expected));
    }
}

#[test]
fn a_step_deadline_is_checked_even_when_the_chain_kind_is_missing() {
    let text = chain(
        "deadline_ms = 1000\n",
        "targets = [\"groq/whisper\"]\ndeadline_ms = 1001\n",
    );
    let kinds: Vec<_> = errors(&text).iter().map(|error| error.kind).collect();

    assert_eq!(
        kinds,
        [ConfigErrorKind::MissingKey, ConfigErrorKind::ExceedsLimit]
    );
}

/// The position of each kind in `ALL`. The match has no arm for "any other
/// kind", so a kind that is added does not compile here until it has a place.
fn place(kind: ConfigErrorKind) -> usize {
    match kind {
        ConfigErrorKind::Syntax => 0,
        ConfigErrorKind::UnknownKey => 1,
        ConfigErrorKind::MissingKey => 2,
        ConfigErrorKind::WrongType => 3,
        ConfigErrorKind::InvalidName => 4,
        ConfigErrorKind::UnknownStrategy => 5,
        ConfigErrorKind::UnknownChainKind => 6,
        ConfigErrorKind::OutOfRange => 7,
        ConfigErrorKind::ExceedsLimit => 8,
        ConfigErrorKind::InvalidSecretRef => 9,
        ConfigErrorKind::InvalidUrl => 10,
        ConfigErrorKind::InvalidTarget => 11,
        ConfigErrorKind::UnknownProvider => 12,
        ConfigErrorKind::NoCredentials => 13,
        ConfigErrorKind::NoTargets => 14,
        ConfigErrorKind::NoSteps => 15,
        ConfigErrorKind::Duplicate => 16,
        ConfigErrorKind::SecretNotSet => 17,
        ConfigErrorKind::InvalidModel => 18,
        ConfigErrorKind::InvalidAddress => 19,
        ConfigErrorKind::UnknownFormat => 20,
        ConfigErrorKind::NoKeys => 21,
        ConfigErrorKind::AuthRequired => 22,
        ConfigErrorKind::InvalidDisplayName => 23,
        ConfigErrorKind::InvalidPath => 24,
        ConfigErrorKind::InvalidLanguage => 25,
        ConfigErrorKind::InvalidVoice => 26,
        ConfigErrorKind::NoVoices => 27,
        ConfigErrorKind::UnknownScript => 28,
        ConfigErrorKind::UnknownChain => 29,
        ConfigErrorKind::WrongChainKind => 30,
        ConfigErrorKind::NestedLanguageChain => 31,
        ConfigErrorKind::UnknownAlias => 32,
        ConfigErrorKind::UnknownUnit => 33,
        ConfigErrorKind::InvalidDate => 34,
        ConfigErrorKind::InvalidPrice => 35,
        ConfigErrorKind::UnknownProxy => 36,
        ConfigErrorKind::UnknownCredential => 37,
        ConfigErrorKind::InvalidUsername => 38,
        ConfigErrorKind::UnknownPassthrough => 39,
        ConfigErrorKind::NotForLocal => 40,
        ConfigErrorKind::UnknownTemporality => 41,
    }
}

#[test]
fn all_lists_every_kind_once() {
    let places: Vec<_> = ConfigErrorKind::ALL.into_iter().map(place).collect();

    assert_eq!(places, (0..42).collect::<Vec<_>>());
}
