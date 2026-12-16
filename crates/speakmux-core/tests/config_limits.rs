//! What a configuration file may hold at most: upper bounds of numbers, the
//! length of names and models, no entry twice; and positions after a
//! byte-order mark.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::time::Duration;

use config_common::{CHAIN_BODY, PROVIDER, STEP, chain, errors, single};
use speakmux_core::config::{
    ConfigErrorKind, MAX_COUNT, MAX_MILLIS, MAX_MODEL_LENGTH, MAX_NAME_LENGTH, Position, TargetRef,
    load,
};

/// Every field that holds milliseconds in a gateway section.
const MILLIS: [(&str, &str); 6] = [
    ("retry", "base_delay_ms"),
    ("retry", "max_delay_ms"),
    ("health", "quota_cooldown_ms"),
    ("health", "auth_cooldown_ms"),
    ("health", "failure_cooldown_ms"),
    ("health", "max_cooldown_ms"),
];

/// Every field that holds a count, with its lowest value.
const COUNTS: [(&str, &str, u32); 3] = [
    ("retry", "max_attempts", 1),
    ("health", "failure_threshold", 1),
    ("latency", "explore_one_in", 2),
];

#[test]
fn the_bounds_are_a_day_and_a_thousand() {
    assert_eq!(Duration::from_millis(MAX_MILLIS), Duration::from_hours(24));
    assert_eq!(MAX_COUNT, 1000);
    assert_eq!(MAX_NAME_LENGTH, 64);
    assert_eq!(MAX_MODEL_LENGTH, 200);
}

#[test]
fn a_time_above_a_day_is_out_of_range() {
    for (section, field) in MILLIS {
        let error = single(
            &format!("[{section}]\n{field} = 86400001\n"),
            ConfigErrorKind::OutOfRange,
            2,
        );
        assert!(error.message.contains(field), "{error}");
        assert!(error.message.contains("from 1 to 86400000"), "{error}");
    }

    let error = single(
        &chain("kind = \"stt\"\ndeadline_ms = 86400001\n", STEP),
        ConfigErrorKind::OutOfRange,
        5,
    );
    assert!(error.message.contains("from 1 to 86400000"), "{error}");
    single(
        &chain(
            "kind = \"stt\"\ndeadline_ms = 86400000\n",
            "targets = [\"groq/whisper\"]\ndeadline_ms = 86400001\n",
        ),
        ConfigErrorKind::OutOfRange,
        8,
    );
    let text = format!(
        "{}[chains.c.health]\nquota_cooldown_ms = 86400001\n",
        chain(CHAIN_BODY, STEP)
    );
    single(&text, ConfigErrorKind::OutOfRange, 9);
}

#[test]
fn a_count_above_a_thousand_is_out_of_range() {
    for (section, field, lowest) in COUNTS {
        let error = single(
            &format!("[{section}]\n{field} = 1001\n"),
            ConfigErrorKind::OutOfRange,
            2,
        );
        assert!(error.message.contains(field), "{error}");
        let range = format!("from {lowest} to 1000");
        assert!(error.message.contains(&range), "{error}");
    }
}

#[test]
fn the_largest_allowed_numbers_load() {
    let text = "\
[retry]
max_attempts = 1000
base_delay_ms = 86400000
max_delay_ms = 86400000

[health]
quota_cooldown_ms = 86400000
auth_cooldown_ms = 86400000
failure_threshold = 1000
failure_cooldown_ms = 86400000
max_cooldown_ms = 86400000

[latency]
explore_one_in = 1000
";
    let config = load(text, "config.toml").unwrap();

    assert_eq!(config.retry.max_attempts, 1000);
    assert_eq!(config.retry.max_delay(), Duration::from_hours(24));
    assert_eq!(config.health.auth_cooldown_ms, 86_400_000);
    assert_eq!(config.latency.explore_one_in, 1000);

    let text = chain(
        "kind = \"stt\"\ndeadline_ms = 86400000\n",
        "targets = [\"groq/whisper\"]\ndeadline_ms = 86400000\n",
    );
    let config = load(&text, "config.toml").unwrap();
    assert_eq!(config.chains["c"].deadline(), Duration::from_hours(24));
}

#[test]
fn a_number_too_large_for_any_integer_is_out_of_range() {
    let too_large = [
        "9223372036854775808",
        "18446744073709551615",
        "18446744073709551616",
        "340282366920938463463374607431768211455",
        "340282366920938463463374607431768211456",
        "-9223372036854775809",
    ];
    for written in too_large {
        let error = single(
            &format!("[retry]\nmax_attempts = {written}\n"),
            ConfigErrorKind::OutOfRange,
            2,
        );
        assert_eq!(error.position.map(|at| at.column), Some(16), "{written}");

        single(
            &format!("[retry]\nbase_delay_ms = {written}\n"),
            ConfigErrorKind::OutOfRange,
            2,
        );
    }
}

#[test]
fn a_provider_or_chain_name_is_at_most_64_characters() {
    let longest = "n".repeat(64);
    let too_long = "n".repeat(65);

    let text = format!(
        "[providers.{longest}]\ncredentials = [\"env:K\"]\n[chains.{longest}]\n{CHAIN_BODY}\
         [[chains.{longest}.steps]]\ntargets = [\"{longest}/m\"]\n"
    );
    load(&text, "config.toml").unwrap();

    let error = single(
        &format!("[providers.{too_long}]\ncredentials = [\"env:K\"]\n"),
        ConfigErrorKind::InvalidName,
        1,
    );
    assert!(error.message.contains("64"), "{error}");
    assert!(!error.message.contains(&too_long), "{error}");

    let text =
        format!("{PROVIDER}[chains.{too_long}]\n{CHAIN_BODY}[[chains.{too_long}.steps]]\n{STEP}");
    single(&text, ConfigErrorKind::InvalidName, 3);
}

#[test]
fn a_provider_kind_follows_the_rule_for_names() {
    let too_long = "k".repeat(65);
    for bad in ["Groq", "open ai", "", "a/b", too_long.as_str()] {
        let text = format!("[providers.host]\nkind = \"{bad}\"\ncredentials = [\"env:K\"]\n");
        let error = single(&text, ConfigErrorKind::InvalidName, 2);

        assert_eq!(error.position.map(|at| at.column), Some(8), "{bad}");
        assert!(error.message.contains("kind"), "{error}");
        assert!(error.message.contains("lowercase"), "{error}");
    }

    let text = "[providers.groq-work]\nkind = \"groq\"\ncredentials = [\"env:K\"]\n";
    let config = load(text, "config.toml").unwrap();
    assert_eq!(config.providers["groq-work"].kind, "groq");
}

#[test]
fn a_model_must_be_short_and_without_spaces_or_empty_parts() {
    let too_long = "m".repeat(201);
    let bad = [
        "groq//m",
        "groq/m/",
        "groq/a//b",
        "groq/a b",
        "groq/a\\tb",
        "groq/a\\u0000b",
        "groq/a\\u00a0b",
        "groq/ m",
        &format!("groq/{too_long}"),
    ];
    for bad in bad {
        let text = chain(CHAIN_BODY, &format!("targets = [\"{bad}\"]\n"));
        let error = single(&text, ConfigErrorKind::InvalidTarget, 7);

        assert!(error.message.contains("provider/model"), "{error}");
        assert!(error.message.contains("200"), "{error}");
    }

    let longest = "m".repeat(200);
    for good in [
        "groq/canopylabs/orpheus-v1-english",
        "groq/whisper-large-v3:latest",
        "groq/Mod\u{e8}le.v2@2026",
        &format!("groq/{longest}"),
    ] {
        let text = chain(CHAIN_BODY, &format!("targets = [\"{good}\"]\n"));
        load(&text, "config.toml").unwrap();
    }
}

#[test]
fn target_ref_parse_is_the_rule_the_file_follows() {
    let target = TargetRef::parse("groq/canopylabs/orpheus-v1-english").unwrap();
    assert_eq!(target.provider, "groq");
    assert_eq!(target.model, "canopylabs/orpheus-v1-english");
    assert_eq!(
        TargetRef::parse(&target.to_string()),
        Some(target),
        "what a target prints is read back as the same target"
    );

    for bad in ["", "groq", "groq/", "/m", "groq//m", "groq/a b", "groq/m\n"] {
        assert_eq!(TargetRef::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn the_same_credential_twice_in_a_provider() {
    let text = "[providers.groq]\ncredentials = [\"env:A\", \"env:B\",\n  \"env:A\", \"env:A\"]\n";
    let found = errors(text);

    let places: Vec<_> = found
        .iter()
        .map(|error| (error.kind, error.position.unwrap()))
        .collect();
    assert_eq!(
        places,
        [
            (ConfigErrorKind::Duplicate, Position { line: 3, column: 3 }),
            (
                ConfigErrorKind::Duplicate,
                Position {
                    line: 3,
                    column: 12
                }
            ),
        ]
    );
    assert!(found[0].message.contains("credentials"), "{}", found[0]);
    assert_eq!(ConfigErrorKind::Duplicate.code(), "duplicate");
}

#[test]
fn the_same_target_twice_in_a_step() {
    let text = chain(
        CHAIN_BODY,
        "targets = [\"groq/a\", \"groq/b\", \"groq/a\"]\n",
    );
    let error = single(&text, ConfigErrorKind::Duplicate, 7);

    assert_eq!(error.position.map(|at| at.column), Some(32));
    assert!(error.message.contains("targets"), "{error}");
}

#[test]
fn the_same_target_in_two_steps_is_allowed() {
    let text = format!("{}[[chains.c.steps]]\n{STEP}", chain(CHAIN_BODY, STEP));

    let config = load(&text, "config.toml").unwrap();

    assert_eq!(config.chains["c"].steps.len(), 2);
}

#[test]
fn a_byte_order_mark_does_not_shift_the_first_line() {
    let error = single("\u{feff}[retries]\n", ConfigErrorKind::UnknownKey, 1);
    assert_eq!(error.position, Some(Position { line: 1, column: 2 }));

    let error = single(
        "\u{feff}retry = { max_attempts = 0 }\n",
        ConfigErrorKind::OutOfRange,
        1,
    );
    assert_eq!(
        error.position,
        Some(Position {
            line: 1,
            column: 26
        })
    );
    assert_eq!(
        errors("retry = { max_attempts = 0 }\n")[0].position,
        error.position
    );

    let error = single("\u{feff}[retry]\nenabled = \n", ConfigErrorKind::Syntax, 2);
    assert_eq!(error.position.map(|at| at.column), Some(11));

    load("\u{feff}", "config.toml").unwrap();
    load("\u{feff}[retry]\nenabled = false\n", "config.toml").unwrap();
}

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
        ConfigErrorKind::InvalidLanguage => 23,
        ConfigErrorKind::InvalidVoice => 24,
        ConfigErrorKind::NoVoices => 25,
        ConfigErrorKind::UnknownScript => 26,
        ConfigErrorKind::UnknownChain => 27,
        ConfigErrorKind::WrongChainKind => 28,
        ConfigErrorKind::NestedLanguageChain => 29,
    }
}

#[test]
fn all_lists_every_kind_once() {
    let places: Vec<_> = ConfigErrorKind::ALL.into_iter().map(place).collect();

    assert_eq!(places, (0..30).collect::<Vec<_>>());
}
