//! The report as a function of a configuration and of which variables are
//! set.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::{Config, load};

use super::report;

const VALID: &str = include_str!("../tests/fixtures/check_config/valid.toml");
const GOLDEN: &str = include_str!("../tests/fixtures/check_config/valid.report.txt");

const SECRET: &str = "sk-report-secret-0123456789";

fn config(text: &str) -> Config {
    load(text, "config.toml").unwrap()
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
    let report = report(&config(VALID), &set(&["SPEAKMUX_CHECK_FIXTURE_KEY_1"]));

    assert_eq!(report, GOLDEN.replace("\r\n", "\n"));
}

#[test]
fn the_report_holds_names_and_never_a_secret() {
    let names = [
        "SPEAKMUX_CHECK_FIXTURE_KEY_1",
        "SPEAKMUX_CHECK_FIXTURE_KEY_2",
        "SPEAKMUX_CHECK_FIXTURE_KEY_3",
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

#[test]
fn a_changed_value_and_a_value_set_on_the_chain_are_marked() {
    let more = "[retry]\nmax_attempts = 5\nbase_delay_ms = 250\n\n[fallback]\nenabled = false\n\n\
                [chains.c.retry]\nmax_delay_ms = 9000\nhonor_retry_after = true\n\n\
                [chains.c.fallback]\nenabled = true\n";

    let report = report(&config(&small(more)), &set(&[]));
    let lines = block(&report, "[retry]");

    // Changed for the whole gateway.
    assert!(lines.contains(&"max_attempts = 5  (changed from 2)"));
    // Written for the gateway with its default value: nothing to mark.
    assert!(lines.contains(&"base_delay_ms = 250"));
    // Changed by the chain's own table.
    assert!(lines.contains(&"max_delay_ms = 9000  (changed from 5000, set on this chain)"));
    // Set by the chain's own table to the default value.
    assert!(lines.contains(&"honor_retry_after = true  (set on this chain)"));
    // Changed for the gateway and set back by the chain.
    let fallback = block(&report, "[fallback]");
    assert_eq!(fallback[1], "enabled = true  (set on this chain)");
}

#[test]
fn the_overrides_of_one_chain_do_not_show_on_another() {
    let more = "[chains.other]\nkind = \"tts\"\ndeadline_ms = 500\n\n[[chains.other.steps]]\n\
                targets = [\"groq/voice\"]\n\n[chains.other.health]\nenabled = false\n";

    let report = report(&config(&small(more)), &set(&[]));

    let first = block(&report, "c");
    let other = block(&report, "other");
    let marked = |line: &&str| line.contains("changed") || line.contains("set on this chain");
    assert!(first.contains(&"enabled = true") && !first.iter().any(marked));
    assert!(other.contains(&"enabled = false  (changed from true, set on this chain)"));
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
            "deadline_ms = 1000  (the chain's)",
            "targets: 1",
            "groq/m: 1 credential",
            "step 2",
            "strategy = \"round_robin\"",
            "deadline_ms = 400",
            "targets: 1",
            "groq/n: 1 credential",
        ]
    );
}

#[test]
fn a_written_target_shows_the_targets_it_expands_to() {
    let text = "[providers.groq]\ncredentials = [\"env:A\", \"env:B\", \"env:C\"]\n\n[chains.c]\n\
                kind = \"stt\"\ndeadline_ms = 1000\n\n[[chains.c.steps]]\n\
                targets = [\"groq/org/model\"]\n";

    let report = report(&config(text), &set(&["B"]));

    assert!(report.contains(
        "        groq/org/model: 3 credentials (groq/org/model, groq/org/model#2, \
         groq/org/model#3)\n"
    ));
    assert_eq!(
        block(&report, "groq")[3..],
        [
            "credentials: 3",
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
    let config = config(text);

    assert!(report(&config, &set(&[])).ends_with("not set (2 of 2): ONLY_A, SHARED\n"));
    assert!(
        report(&config, &set(&["SHARED", "ONLY_A"]))
            .ends_with("Environment variables: all 2 are set\n")
    );
    assert!(
        report(&load("", "config.toml").unwrap(), &set(&[]))
            .ends_with("Chains (0)\n\nEnvironment variables: none referenced\n")
    );
}
