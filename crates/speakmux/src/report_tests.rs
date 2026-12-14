//! The report as a function of a configuration and of which variables are
//! set.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::{Config, load};

use super::report;

const VALID: &str = include_str!("../tests/fixtures/check_config/valid.toml");
const GOLDEN: &str = include_str!("../tests/fixtures/check_config/valid.report.txt");

const SECRET: &str = "sk-report-secret-0123456789";

/// Authentication off, which the default `listen` allows.
const OPEN: &str = "[server.auth]\nenabled = false\n";

/// `text` with authentication off after it, unless it writes `[server…]`.
fn config(text: &str) -> Config {
    let text = if text.contains("[server") {
        text.to_owned()
    } else {
        format!("{text}\n{OPEN}")
    };
    load(&text, "config.toml").unwrap()
}

fn set(names: &[&str]) -> BTreeMap<String, String> {
    names
        .iter()
        .map(|name| ((*name).to_owned(), SECRET.to_owned()))
        .collect()
}

/// The lines of `report` from the one that is `first`, without their
/// indentation, up to the next blank line.
fn block<'a>(report: &'a str, first: &str) -> Vec<&'a str> {
    report
        .lines()
        .skip_while(|line| line.trim() != first)
        .take_while(|line| !line.is_empty())
        .map(str::trim)
        .collect()
}

/// One provider with one key and one chain with one step, then `more`.
fn small(more: &str) -> String {
    format!(
        "[providers.groq]\ncredentials = [\"env:KEY_A\"]\n\n[chains.c]\nkind = \"stt\"\n\
         deadline_ms = 1000\n\n[[chains.c.steps]]\ntargets = [\"groq/m\"]\n\n{more}"
    )
}

#[test]
fn the_report_of_the_fixture_is_the_golden_file() {
    let set = set(&[
        "SPEAKMUX_CHECK_FIXTURE_KEY_1",
        "SPEAKMUX_CHECK_FIXTURE_GATEWAY_KEY",
    ]);

    let report = report(&config(VALID), &set);

    assert_eq!(report, GOLDEN.replace("\r\n", "\n"));
}

#[test]
fn the_report_holds_names_and_never_a_secret() {
    let names = [
        "SPEAKMUX_CHECK_FIXTURE_KEY_1",
        "SPEAKMUX_CHECK_FIXTURE_KEY_2",
        "SPEAKMUX_CHECK_FIXTURE_KEY_3",
        "SPEAKMUX_CHECK_FIXTURE_GATEWAY_KEY",
    ];

    let report = report(&config(VALID), &set(&names));

    assert!(!report.contains(SECRET));
    for name in names {
        assert!(report.contains(&format!("env:{name} is set")), "{name}");
    }
}

#[test]
fn every_line_ends_with_a_line_feed_and_none_with_a_space() {
    let report = report(&config(VALID), &set(&[]));

    assert!(report.ends_with('\n') && !report.contains('\r'));
    for line in report.lines() {
        assert_eq!(line, line.trim_end(), "trailing space");
    }
}

#[test]
fn a_default_value_has_no_mark() {
    let report = report(&config(&small("")), &set(&[]));

    assert_eq!(
        block(&report, "[retry]"),
        [
            "[retry]",
            "enabled = true",
            "max_attempts = 2",
            "base_delay_ms = 250",
            "max_delay_ms = 5000",
            "honor_retry_after = true",
            "[fallback]",
            "enabled = true",
            "on_auth = true",
            "on_quota = true",
            "on_too_large = true",
            "on_unsupported = true",
            "on_provider_error = true",
            "[health]",
            "enabled = true",
            "quota_cooldown_ms = 60000",
            "auth_cooldown_ms = 600000",
            "failure_threshold = 3",
            "failure_cooldown_ms = 30000",
            "max_cooldown_ms = 300000",
            "[latency]  (not used: no strategy of this chain is \"latency\")",
            "weight = 0.2",
            "explore_one_in = 10",
        ]
    );
}

/// A mark says where a value comes from: the default, the gateway's
/// section or the chain's own table.
#[test]
fn a_mark_names_the_default_the_gateway_and_the_chain() {
    let more = "[retry]\nmax_attempts = 5\nbase_delay_ms = 250\nmax_delay_ms = 7000\n\n\
                [fallback]\nenabled = false\n\n[health]\nfailure_threshold = 4\n\n\
                [chains.c.retry]\nmax_delay_ms = 9000\nhonor_retry_after = true\n\n\
                [chains.c.fallback]\nenabled = true\n\n[chains.c.health]\nfailure_threshold = 4\n";

    let report = report(&config(&small(more)), &set(&[]));
    let lines = block(&report, "[retry]");

    // Set for the whole gateway to another value than the default.
    assert!(lines.contains(&"max_attempts = 5  (default 2)"));
    // Written for the gateway with its default value: nothing to mark.
    assert!(lines.contains(&"base_delay_ms = 250"));
    // The chain's own table sets a third value.
    assert!(
        lines.contains(&"max_delay_ms = 9000  (default 5000; gateway 7000; set on this chain)")
    );
    // The chain's own table writes the default value.
    assert!(lines.contains(&"honor_retry_after = true  (set on this chain)"));
    // Changed for the gateway and set back to the default by the chain.
    assert!(lines.contains(&"enabled = true  (gateway false; set on this chain)"));
    // The chain writes the value the gateway already has.
    assert!(lines.contains(&"failure_threshold = 4  (default 3; set on this chain)"));
    assert!(!report.contains("changed"));
}

/// The marks are explained once, above the chains, and only where there is
/// a chain to read them on.
#[test]
fn the_marks_are_explained_above_the_chains() {
    let report_of = |text: &str| report(&config(text), &set(&[]));

    let with_chain = report_of(&small(""));
    assert_eq!(
        block(&with_chain, "Marks on a value:"),
        [
            "Marks on a value:",
            "no mark              the value is the default",
            "(default N)          the value is not the default, which is N; alone, it is set in \
             the gateway's section",
            "(set on this chain)  the chain's own table sets the value",
            "(gateway N)          the gateway's section says N and the chain sets another value",
        ]
    );
    assert!(!report_of("").contains("Marks"));
}

#[test]
fn the_other_fields_of_a_disabled_section_are_marked_as_not_used() {
    let disabled = "(disabled: its other fields are not used)";
    let more = "[retry]\nenabled = false\n\n[chains.c.health]\nenabled = false\n";

    let report = report(&config(&small(more)), &set(&[]));
    let lines = block(&report, "c");

    assert!(lines.contains(&format!("[retry]  {disabled}").as_str()));
    assert!(lines.contains(&"[fallback]"));
    assert!(lines.contains(&format!("[health]  {disabled}").as_str()));
    // The switch itself keeps its own mark.
    assert!(lines.contains(&"enabled = false  (default true)"));
    assert!(lines.contains(&"enabled = false  (default true; set on this chain)"));
}

#[test]
fn a_file_without_a_chain_says_that_nothing_can_be_routed() {
    let report_of = |text: &str| report(&config(text), &set(&[]));

    assert!(report_of("").starts_with(
        "Providers (0)\n\nChains (0)\n\nNote: the file defines no provider and no chain, so no \
         request can be routed.\n\nGateway settings\n"
    ));
    let local = "[providers.local]\nkind = \"openai_compatible\"\n\
                 base_url = \"http://127.0.0.1:1/v1\"\ncredentials = [\"env:KEY_A\"]\n";
    assert!(
        report_of(local)
            .contains("\nNote: the file defines no chain, so no request can be routed.\n")
    );
    let only_a_provider = "[providers.groq]\ncredentials = [\"env:KEY_A\"]\n";
    assert!(report_of(only_a_provider).contains(
        "\nNote: the file defines no chain, so a request can name only a direct model, \
         `provider/model`.\n"
    ));
    assert!(!report_of(&small("")).contains("Note:"));
}

#[test]
fn the_overrides_of_one_chain_do_not_show_on_another() {
    let more = "[chains.other]\nkind = \"tts\"\ndeadline_ms = 500\n\n[[chains.other.steps]]\n\
                targets = [\"groq/voice\"]\n\n[chains.other.health]\nenabled = false\n";

    let report = report(&config(&small(more)), &set(&[]));

    let first = block(&report, "c");
    let other = block(&report, "other");
    let marked = |line: &&str| line.contains("default") || line.contains("set on this chain");
    assert!(first.contains(&"enabled = true") && !first.iter().any(marked));
    assert!(other.contains(&"enabled = false  (default true; set on this chain)"));
}

#[test]
fn a_step_shows_its_own_deadline_or_the_chains() {
    let more = "[[chains.c.steps]]\ntargets = [\"groq/n\"]\ndeadline_ms = 400\n\
                strategy = \"round_robin\"\n";

    let report = report(&config(&small(more)), &set(&[]));
    let lines = block(&report, "c");

    let first = lines.iter().position(|line| *line == "step 1").unwrap();
    assert_eq!(
        lines[first..first + 10],
        [
            "step 1",
            "strategy = \"ordered\"",
            "deadline_ms = 1000  (the chain's deadline; the step sets none)",
            "targets (1):",
            "groq/m: 1 key (env:KEY_A)",
            "step 2",
            "strategy = \"round_robin\"",
            "deadline_ms = 400",
            "targets (1):",
            "groq/n: 1 key (env:KEY_A)",
        ]
    );
}

#[test]
fn a_written_target_shows_the_keys_it_is_tried_with_by_their_variables() {
    let text = "[providers.groq]\ncredentials = [\"env:A\", \"env:B\", \"env:C\"]\n\n[chains.c]\n\
                kind = \"stt\"\ndeadline_ms = 1000\n\n[[chains.c.steps]]\n\
                targets = [\"groq/org/model\"]\n";

    let report = report(&config(text), &set(&["B"]));

    assert!(report.contains("        groq/org/model: 3 keys (env:A, env:B, env:C)\n"));
    assert!(
        !report.contains('#'),
        "no place number without its variable"
    );
    assert_eq!(
        block(&report, "groq")[3..7],
        [
            "credentials (3):",
            "env:A is not set",
            "env:B is set",
            "env:C is not set"
        ]
    );
    assert!(report.ends_with("Environment variables not set (2 of 3): A, C\n"));
}

#[test]
fn latency_is_in_use_when_a_step_or_a_provider_of_the_chain_has_the_strategy() {
    let unused = "(not used: no strategy of this chain is \"latency\")";
    let by_step = small("").replace(
        "targets = [\"groq/m\"]",
        "targets = [\"groq/m\"]\nstrategy = \"latency\"",
    );
    let by_provider = small("").replace("[chains.c]", "strategy = \"latency\"\n\n[chains.c]");

    assert!(report(&config(&small("")), &set(&[])).contains(unused));
    assert!(!report(&config(&by_step), &set(&[])).contains(unused));
    assert!(!report(&config(&by_provider), &set(&[])).contains(unused));
}

#[test]
fn the_last_line_counts_each_variable_once() {
    let text = "[providers.a]\nkind = \"groq\"\ncredentials = [\"env:SHARED\", \"env:ONLY_A\"]\n\n\
                [providers.b]\nkind = \"groq\"\ncredentials = [\"env:SHARED\"]\n";
    let shared = config(text);

    assert!(report(&shared, &set(&[])).ends_with("not set (2 of 2): ONLY_A, SHARED\n"));
    assert!(
        report(&shared, &set(&["SHARED", "ONLY_A"]))
            .ends_with("Environment variables: all 2 are set\n")
    );
    assert!(
        report(&config(""), &set(&[])).ends_with("\n\nEnvironment variables: none referenced\n")
    );
}

#[test]
fn the_gateway_settings_follow_the_chains_with_their_defaults_unmarked() {
    let report = report(&config(&small("")), &set(&[]));

    assert_eq!(
        block(&report, "Gateway settings"),
        ["Gateway settings"],
        "a blank line follows the heading"
    );
    assert_eq!(
        block(&report, "[server]"),
        [
            "[server]",
            "listen = \"127.0.0.1:8080\"",
            "max_request_bytes = 26214400",
            "default_speech_format = \"wav\"",
            "direct_deadline_ms = 30000",
            "log_provider_messages = false",
            "[server.auth]  (disabled: its other fields are not used)",
            "enabled = false  (default true)",
            "keys = []",
            "[chunking]",
            "enabled = true",
        ]
    );
}

#[test]
fn a_gateway_value_that_is_not_the_default_is_marked_and_each_key_says_if_it_is_set() {
    let more = "[server]\nlisten = \"[::1]:9000\"\ndefault_speech_format = \"pcm\"\n\
                log_provider_messages = true\n\n[server.auth]\n\
                keys = [\"env:GATEWAY_A\", \"env:GATEWAY_B\"]\n\n[chunking]\nenabled = false\n";

    let report = report(&config(&small(more)), &set(&["GATEWAY_B"]));

    assert_eq!(
        block(&report, "[server]"),
        [
            "[server]",
            "listen = \"[::1]:9000\"  (default \"127.0.0.1:8080\")",
            "max_request_bytes = 26214400",
            "default_speech_format = \"pcm\"  (default \"wav\")",
            "direct_deadline_ms = 30000",
            "log_provider_messages = true  (default false)",
            "[server.auth]",
            "enabled = true",
            "keys = [\"env:GATEWAY_A\", \"env:GATEWAY_B\"]  (default [])",
            "env:GATEWAY_A is not set",
            "env:GATEWAY_B is set",
            "[chunking]",
            "enabled = false  (default true)",
        ]
    );
    assert!(report.ends_with("Environment variables not set (2 of 3): GATEWAY_A, KEY_A\n"));
    assert!(!report.contains(SECRET));
}

#[test]
fn the_models_of_a_provider_entry_are_listed_under_it() {
    let text = "[providers.local]\nkind = \"openai_compatible\"\n\
                base_url = \"http://127.0.0.1:1/v1\"\ncredentials = [\"env:A\"]\n\
                models = [\"m-1\", \"org/m-2\"]\n";

    let listed = report(&config(text), &set(&[]));

    assert_eq!(
        block(&listed, "local")[4..],
        [
            "credentials (1):",
            "env:A is not set",
            "models (2):",
            "m-1",
            "org/m-2",
            "direct models (2):",
            "local/m-1 (stt, tts)",
            "local/org/m-2 (stt, tts)",
        ]
    );
    assert!(!report(&config(&small("")), &set(&[])).contains("\n    models"));
}

/// The models a request may name directly: those of the kind's manifest,
/// or of `models`, each with the sides it serves.
#[test]
fn the_direct_models_of_an_entry_are_listed_under_it() {
    let groq = "[providers.groq]\ncredentials = [\"env:A\"]\n";
    let all = report(&config(groq), &set(&[]));
    assert_eq!(
        block(&all, "groq")[5..],
        [
            "direct models (4):",
            "groq/whisper-large-v3 (stt)",
            "groq/whisper-large-v3-turbo (stt)",
            "groq/canopylabs/orpheus-v1-english (tts)",
            "groq/canopylabs/orpheus-arabic-saudi (tts)",
        ]
    );

    let chosen = format!("{groq}models = [\"whisper-large-v3\"]\n");
    let one = report(&config(&chosen), &set(&[]));
    assert_eq!(
        block(&one, "groq")[7..],
        ["direct models (1):", "groq/whisper-large-v3 (stt)"]
    );

    let local = "[providers.local]\nkind = \"openai_compatible\"\n\
                 base_url = \"http://127.0.0.1:1/v1\"\ncredentials = [\"env:A\"]\n";
    let none = report(&config(local), &set(&[]));
    assert_eq!(block(&none, "local").last(), Some(&"direct models (0)"));
}
