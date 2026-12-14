//! Configuration files that must not load because of a chain, a step, a
//! target or an override on a chain.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use config_common::{CHAIN_BODY, PROVIDER, STEP, chain, open, single};
use speakmux_core::config::{ConfigErrorKind, load};

#[test]
fn the_helpers_build_a_file_that_loads() {
    load(&open(&chain(CHAIN_BODY, STEP)), "config.toml").unwrap();
}

#[test]
fn unknown_key_in_a_provider_a_chain_a_step_and_an_override() {
    single(
        "[providers.groq]\ncredentials = [\"env:K\"]\nurl = \"x\"\n",
        ConfigErrorKind::UnknownKey,
        3,
    );
    single(
        &chain("kind = \"stt\"\ndeadline_ms = 1000\ndeadline = 5\n", STEP),
        ConfigErrorKind::UnknownKey,
        6,
    );
    single(
        &chain(CHAIN_BODY, "targets = [\"groq/whisper\"]\nstrategi = 1\n"),
        ConfigErrorKind::UnknownKey,
        8,
    );
    let text = format!("{}[chains.c.retry]\nmax = 1\n", chain(CHAIN_BODY, STEP));
    single(&text, ConfigErrorKind::UnknownKey, 9);
}

#[test]
fn unknown_and_missing_chain_kind() {
    let error = single(
        &chain("kind = \"asr\"\ndeadline_ms = 1000\n", STEP),
        ConfigErrorKind::UnknownChainKind,
        4,
    );
    assert!(error.message.contains("stt"), "{error}");
    assert!(error.message.contains("tts"), "{error}");

    let error = single(
        &chain("deadline_ms = 1000\n", STEP),
        ConfigErrorKind::MissingKey,
        3,
    );
    assert!(error.message.contains("kind"), "{error}");
}

#[test]
fn missing_chain_deadline() {
    let error = single(
        &chain("kind = \"stt\"\n", STEP),
        ConfigErrorKind::MissingKey,
        3,
    );

    assert!(error.message.contains("deadline_ms"), "{error}");
}

#[test]
fn an_override_is_checked_against_the_effective_value() {
    // The gateway allows 2000; the chain raises only `base_delay_ms`, above
    // the gateway's `max_delay_ms`, which it inherits.
    let text = format!(
        "[retry]\nbase_delay_ms = 1000\nmax_delay_ms = 2000\n{}[chains.c.retry]\nbase_delay_ms = 3000\n",
        chain(CHAIN_BODY, STEP)
    );
    let error = single(&text, ConfigErrorKind::ExceedsLimit, 12);
    assert!(error.message.contains("2000"), "{error}");

    // Lowering only `max_delay_ms` below the inherited base is the same error.
    let text = format!(
        "{}[chains.c.retry]\nmax_delay_ms = 200\n",
        chain(CHAIN_BODY, STEP)
    );
    single(&text, ConfigErrorKind::ExceedsLimit, 9);

    // An override that sets both consistently is fine, whatever the gateway has.
    let text = format!(
        "{}[chains.c.retry]\nbase_delay_ms = 7000\nmax_delay_ms = 9000\n",
        chain(CHAIN_BODY, STEP)
    );
    load(&open(&text), "config.toml").unwrap();

    let text = format!(
        "{}[chains.c.health]\nmax_cooldown_ms = 1000\n",
        chain(CHAIN_BODY, STEP)
    );
    single(&text, ConfigErrorKind::ExceedsLimit, 9);
}

#[test]
fn an_override_field_is_range_checked() {
    let text = format!(
        "{}[chains.c.retry]\nmax_attempts = 0\n",
        chain(CHAIN_BODY, STEP)
    );
    single(&text, ConfigErrorKind::OutOfRange, 9);

    let text = format!(
        "{}[chains.c.latency]\nweight = 2.0\n",
        chain(CHAIN_BODY, STEP)
    );
    single(&text, ConfigErrorKind::OutOfRange, 9);
}

/// With 1 every request would put a target other than the fastest first.
#[test]
fn explore_one_in_starts_at_two_for_the_gateway_and_for_a_chain() {
    let error = single(
        "[latency]\nexplore_one_in = 1\n",
        ConfigErrorKind::OutOfRange,
        2,
    );
    assert!(error.message.contains("`explore_one_in`"), "{error}");
    assert!(error.message.contains("from 2 to 1000"), "{error}");

    let text = format!(
        "{}[chains.c.latency]\nexplore_one_in = 1\n",
        chain(CHAIN_BODY, STEP)
    );
    let error = single(&text, ConfigErrorKind::OutOfRange, 9);
    assert!(error.message.contains("from 2 to 1000"), "{error}");

    let config = load(&open("[latency]\nexplore_one_in = 2\n"), "config.toml").unwrap();
    assert_eq!(config.latency.explore_one_in, 2);
}

#[test]
fn target_without_a_slash_or_with_an_empty_part() {
    for bad in ["whisper", "groq/", "/whisper", ""] {
        let step = format!("targets = [\"{bad}\"]\n");
        let error = single(&chain(CHAIN_BODY, &step), ConfigErrorKind::InvalidTarget, 7);
        assert!(error.message.contains("provider/model"), "{error}");
    }
}

#[test]
fn target_naming_a_provider_that_is_not_configured() {
    let error = single(
        &chain(
            CHAIN_BODY,
            "targets = [\"groq/a\",\n  \"deepgram/nova-3\"]\n",
        ),
        ConfigErrorKind::UnknownProvider,
        8,
    );

    assert!(error.message.contains("deepgram"), "{error}");
    assert!(error.message.contains("groq"), "{error}");
    assert_eq!(error.position.map(|at| at.column), Some(3));
}

#[test]
fn step_with_no_targets() {
    single(
        &chain(CHAIN_BODY, "targets = []\n"),
        ConfigErrorKind::NoTargets,
        7,
    );
    single(
        &chain(CHAIN_BODY, "strategy = \"ordered\"\n"),
        ConfigErrorKind::NoTargets,
        6,
    );
}

#[test]
fn chain_with_no_steps() {
    let text = format!("{PROVIDER}[chains.c]\n{CHAIN_BODY}");
    let error = single(&text, ConfigErrorKind::NoSteps, 3);
    assert_eq!(error.position.map(|at| at.column), Some(9));

    let text = format!("{PROVIDER}[chains.c]\n{CHAIN_BODY}steps = []\n");
    single(&text, ConfigErrorKind::NoSteps, 3);
}

#[test]
fn step_deadline_above_the_chain_deadline() {
    let error = single(
        &chain(
            CHAIN_BODY,
            "targets = [\"groq/whisper\"]\ndeadline_ms = 1001\n",
        ),
        ConfigErrorKind::ExceedsLimit,
        8,
    );
    assert!(error.message.contains("1000"), "{error}");

    load(
        &open(&chain(
            CHAIN_BODY,
            "targets = [\"groq/whisper\"]\ndeadline_ms = 1000\n",
        )),
        "config.toml",
    )
    .unwrap();
}

#[test]
fn chain_name_with_a_forbidden_character() {
    let text = format!(
        "{PROVIDER}[chains.\"My Chain\"]\n{CHAIN_BODY}[[chains.\"My Chain\".steps]]\n{STEP}"
    );

    single(&text, ConfigErrorKind::InvalidName, 3);
}
