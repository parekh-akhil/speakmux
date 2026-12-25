//! Configuration files that must not load: syntax, keys, types, the routing
//! sections, providers and secrets. Each error has a kind, a position and a
//! message that says what is allowed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use config_common::{CHAIN_BODY, STEP, chain, errors, single};
use speakmux_core::config::{ConfigErrorKind, Passthrough, Position, load};

#[test]
fn invalid_toml() {
    let error = single("[retry]\nenabled = \n", ConfigErrorKind::Syntax, 2);

    assert_eq!(error.position.map(|at| at.column), Some(11));
}

#[test]
fn duplicate_key() {
    single(
        "[retry]\nenabled = true\nenabled = false\n",
        ConfigErrorKind::Syntax,
        3,
    );
}

#[test]
fn unknown_key_at_the_top() {
    let error = single("[retry]\n\n[retries]\n", ConfigErrorKind::UnknownKey, 3);

    assert!(error.message.contains("retries"), "{error}");
    assert!(error.message.contains("health"), "{error}");
}

#[test]
fn unknown_key_in_a_section() {
    let error = single(
        "[retry]\nenabled = true\nattempts = 3\n",
        ConfigErrorKind::UnknownKey,
        3,
    );

    assert_eq!(
        error.position,
        Some(Position { line: 3, column: 1 }),
        "{error}"
    );
    assert!(error.message.contains("max_attempts"), "{error}");
}

#[test]
fn wrong_type() {
    single(
        "[retry]\nenabled = \"yes\"\n",
        ConfigErrorKind::WrongType,
        2,
    );
    single(
        "[retry]\nmax_attempts = 1.5\n",
        ConfigErrorKind::WrongType,
        2,
    );
}

#[test]
fn unknown_strategy_on_a_provider_and_on_a_step() {
    let error = single(
        "[providers.groq]\ncredentials = [\"env:K\"]\nstrategy = \"fastest\"\n",
        ConfigErrorKind::UnknownStrategy,
        3,
    );
    for allowed in ["ordered", "round_robin", "latency"] {
        assert!(error.message.contains(allowed), "{error}");
    }

    single(
        &chain(
            CHAIN_BODY,
            "targets = [\"groq/whisper\"]\nstrategy = \"random\"\n",
        ),
        ConfigErrorKind::UnknownStrategy,
        8,
    );
}

#[test]
fn passthrough_is_off_until_it_is_one_of_three_words() {
    let entry = "[providers.groq]\ncredentials = [\"env:K\"]\n";
    let read = |line: &str| {
        let config = load(&format!("{entry}{line}\n"), "config.toml").unwrap();
        config.providers["groq"].passthrough
    };
    assert_eq!(read(""), Passthrough::Off);
    assert_eq!(read("passthrough = \"off\""), Passthrough::Off);
    assert_eq!(read("passthrough = \"speech\""), Passthrough::Speech);
    assert_eq!(read("passthrough = \"all\""), Passthrough::All);

    let error = single(
        &format!("{entry}passthrough = \"ALL\"\n"),
        ConfigErrorKind::UnknownPassthrough,
        3,
    );
    for allowed in ["`off`", "`speech`", "`all`"] {
        assert!(error.message.contains(allowed), "{error}");
    }
    single(
        &format!("{entry}passthrough = true\n"),
        ConfigErrorKind::WrongType,
        3,
    );
}

#[test]
fn max_attempts_zero() {
    let error = single(
        "[retry]\nmax_attempts = 0\n",
        ConfigErrorKind::OutOfRange,
        2,
    );

    assert!(error.message.contains("max_attempts"), "{error}");
    assert!(error.message.contains('1'), "{error}");
}

#[test]
fn zero_where_a_positive_value_is_needed() {
    let cases = [
        ("retry", "base_delay_ms"),
        ("retry", "max_delay_ms"),
        ("health", "quota_cooldown_ms"),
        ("health", "auth_cooldown_ms"),
        ("health", "failure_threshold"),
        ("health", "failure_cooldown_ms"),
        ("health", "max_cooldown_ms"),
        ("latency", "explore_one_in"),
    ];
    for (section, field) in cases {
        let text = format!("[{section}]\n{field} = 0\n");
        let error = single(&text, ConfigErrorKind::OutOfRange, 2);
        assert!(error.message.contains(field), "{error}");
    }

    single(
        &chain("kind = \"stt\"\ndeadline_ms = 0\n", STEP),
        ConfigErrorKind::OutOfRange,
        5,
    );
    single(
        &chain(
            CHAIN_BODY,
            "targets = [\"groq/whisper\"]\ndeadline_ms = 0\n",
        ),
        ConfigErrorKind::OutOfRange,
        8,
    );
}

#[test]
fn negative_and_too_large_numbers() {
    single(
        "[retry]\nbase_delay_ms = -5\n",
        ConfigErrorKind::OutOfRange,
        2,
    );
    single(
        "[retry]\nmax_attempts = 4294967296\n",
        ConfigErrorKind::OutOfRange,
        2,
    );
}

#[test]
fn base_delay_above_max_delay() {
    let error = single(
        "[retry]\nbase_delay_ms = 6000\n",
        ConfigErrorKind::ExceedsLimit,
        2,
    );
    assert!(error.message.contains("max_delay_ms"), "{error}");

    single(
        "[retry]\nmax_delay_ms = 100\n",
        ConfigErrorKind::ExceedsLimit,
        2,
    );
    single(
        "[retry]\nmax_delay_ms = 300\nbase_delay_ms = 301\n",
        ConfigErrorKind::ExceedsLimit,
        3,
    );
    load(
        "[retry]\nmax_delay_ms = 300\nbase_delay_ms = 300\n",
        "config.toml",
    )
    .unwrap();
}

#[test]
fn failure_cooldown_above_max_cooldown() {
    let error = single(
        "[health]\nfailure_cooldown_ms = 300001\n",
        ConfigErrorKind::ExceedsLimit,
        2,
    );

    assert!(error.message.contains("max_cooldown_ms"), "{error}");
}

#[test]
fn weight_outside_zero_to_one() {
    for bad in ["0.0", "-0.1", "1.5", "0", "2", "nan", "inf"] {
        let text = format!("[latency]\nweight = {bad}\n");
        let error = single(&text, ConfigErrorKind::OutOfRange, 2);
        assert!(error.message.contains("weight"), "{error}");
    }
}

#[test]
fn entry_name_with_a_forbidden_character() {
    for bad in ["Groq", "my.groq", "my groq", "grøq", "", "a/b"] {
        let text = format!("[providers.\"{bad}\"]\ncredentials = [\"env:K\"]\n");
        let error = single(&text, ConfigErrorKind::InvalidName, 1);
        assert!(error.message.contains("lowercase"), "{error}");
    }
    for good in ["groq", "groq-2", "my_groq", "2nd-host"] {
        let text = format!("[providers.{good}]\ncredentials = [\"env:K\"]\n");
        load(&text, "config.toml").unwrap();
    }
}

#[test]
fn provider_with_no_credentials() {
    let error = single(
        "[retry]\n[providers.groq]\n",
        ConfigErrorKind::NoCredentials,
        2,
    );
    assert_eq!(error.position.map(|at| at.column), Some(12));

    single(
        "[providers.groq]\ncredentials = []\n",
        ConfigErrorKind::NoCredentials,
        2,
    );
}

#[test]
fn a_secret_written_in_plain_text_is_rejected_without_repeating_it() {
    let secret = "gsk_live_0123456789abcdefABCDEF";
    let text = format!("[providers.groq]\ncredentials = [\"env:GROQ_KEY\", \"{secret}\"]\n");

    let all = load(&text, "config.toml").unwrap_err();
    let error = single(&text, ConfigErrorKind::InvalidSecretRef, 2);

    assert_eq!(error.position.map(|at| at.column), Some(32));
    assert!(error.message.contains("credentials"), "{error}");
    assert!(error.message.contains("env:NAME"), "{error}");
    for rendered in [
        error.to_string(),
        format!("{error:?}"),
        all.to_string(),
        format!("{all:?}"),
    ] {
        assert!(!rendered.contains(secret), "{rendered}");
        assert!(!rendered.contains("gsk_"), "{rendered}");
    }
}

#[test]
fn a_secret_where_a_list_belongs_is_rejected_without_repeating_it() {
    let secret = "gsk_live_0123456789abcdefABCDEF";
    let cases = [
        (
            format!("[providers.groq]\ncredentials = \"{secret}\"\n"),
            ConfigErrorKind::WrongType,
        ),
        (
            format!("[providers.groq]\ncredentials = [\"{secret}]\n"),
            ConfigErrorKind::Syntax,
        ),
        (
            format!("[providers.groq]\ncredentials = {secret}\n"),
            ConfigErrorKind::Syntax,
        ),
    ];
    for (text, kind) in cases {
        let error = single(&text, kind, 2);
        assert!(!error.to_string().contains("gsk_"), "{error}");
        assert!(!format!("{error:?}").contains("gsk_"), "{error:?}");
    }
}

#[test]
fn a_wrong_type_message_says_what_is_expected() {
    let error = single(
        "[retry]\nenabled = \"yes\"\n",
        ConfigErrorKind::WrongType,
        2,
    );
    assert!(error.message.contains("boolean"), "{error}");
    assert!(!error.message.contains("yes"), "{error}");

    let error = single("retry = 5\n", ConfigErrorKind::WrongType, 1);
    assert!(error.message.contains("a table"), "{error}");

    let cases = [
        ("providers = 3\n", "a table"),
        ("[retry]\nmax_attempts = 1.5\n", "a whole number"),
        ("[latency]\nweight = \"high\"\n", "a number"),
        ("[providers.groq]\ncredentials = 5\n", "a list"),
        ("[providers.groq]\ncredentials = [5]\n", "a string"),
    ];
    for (text, expected) in cases {
        let error = &errors(text)[0];
        assert_eq!(error.kind, ConfigErrorKind::WrongType, "{error}");
        assert!(error.message.ends_with(expected), "{error}");
    }
}

#[test]
fn a_bad_base_url_is_rejected_without_repeating_it() {
    for bad in ["not a url", "ftp://user:hunter2@example.com/", "/v1"] {
        let text = format!("[providers.groq]\nbase_url = \"{bad}\"\ncredentials = [\"env:K\"]\n");
        let error = single(&text, ConfigErrorKind::InvalidUrl, 2);
        assert!(error.message.contains("base_url"), "{error}");
        assert!(error.message.contains("https"), "{error}");
        assert!(!error.message.contains("hunter2"), "{error}");
    }
}

#[test]
fn every_error_is_reported_in_file_order() {
    let text = "\
[providers.Groq]
credentials = [\"plain\"]
strategy = \"fastest\"

[retry]
max_attempts = 0

[chains.c]
kind = \"stt\"
deadline_ms = 1000

[[chains.c.steps]]
targets = [\"nowhere/model\"]
deadline_ms = 5000

[latency]
weight = 7.0
";
    let found = errors(text);

    let summary: Vec<_> = found
        .iter()
        .map(|error| (error.kind, error.position.unwrap().line))
        .collect();
    assert_eq!(
        summary,
        [
            (ConfigErrorKind::InvalidName, 1),
            (ConfigErrorKind::InvalidSecretRef, 2),
            (ConfigErrorKind::UnknownStrategy, 3),
            (ConfigErrorKind::OutOfRange, 6),
            (ConfigErrorKind::UnknownProvider, 13),
            (ConfigErrorKind::ExceedsLimit, 14),
            (ConfigErrorKind::OutOfRange, 17),
        ]
    );
}

#[test]
fn an_error_prints_as_file_line_column_message() {
    let all = load("[retry]\nmax_attempts = 0\n", "etc/config.toml").unwrap_err();
    let error = &all.errors()[0];

    assert_eq!(all.errors().len(), 1);
    assert_eq!(
        error.to_string(),
        format!("etc/config.toml:2:16: {}", error.message)
    );
    assert_eq!(all.to_string(), error.to_string());
    assert_eq!(error.kind.code(), "out_of_range");
}

#[test]
fn several_errors_print_one_per_line() {
    let all = load(
        "[retry]\nmax_attempts = 0\nbase_delay_ms = 0\n",
        "config.toml",
    )
    .unwrap_err();

    let printed = all.to_string();
    let lines: Vec<_> = printed.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].starts_with("config.toml:2:16: "), "{printed}");
    assert!(lines[1].starts_with("config.toml:3:17: "), "{printed}");
}

#[test]
fn a_column_counts_characters_not_bytes() {
    let error = single(
        "[retry]\nenabled = true # é\nmax_attempts = 0 # é\n",
        ConfigErrorKind::OutOfRange,
        3,
    );
    assert_eq!(error.position.map(|at| at.column), Some(16));

    let text = "[providers.groq]\ncredentials = [\"env:K\"]\n[chains.c]\nkind = \"stt\"\ndeadline_ms = 1\n[[chains.c.steps]]\ntargets = [\"é/m\", \"nowhere/m\"]\n";
    let found = errors(text);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(
        found[1].position,
        Some(Position {
            line: 7,
            column: 19
        })
    );
}

#[test]
fn every_kind_has_a_distinct_code() {
    let codes: Vec<_> = ConfigErrorKind::ALL
        .iter()
        .map(|kind| kind.code())
        .collect();
    let mut unique = codes.clone();
    unique.sort_unstable();
    unique.dedup();

    assert_eq!(unique.len(), codes.len());
    assert!(
        codes
            .iter()
            .all(|code| code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
    );
}
