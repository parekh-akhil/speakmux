//! The report as a function of a configuration and of which variables are
//! set.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::{ConfigErrorKind, load};

use super::report;

const VALID: &str = include_str!("../tests/fixtures/check_config/valid.toml");
const GOLDEN: &str = include_str!("../tests/fixtures/check_config/valid.report.txt");

/// The line of `[language.scripts]` when the file writes no such table.
pub(super) const DEFAULT_SCRIPTS: &str = "scripts (22): armenian = \"hy\", bengali = \"bn\", devanagari = \"hi\", ethiopic = \"am\", georgian = \"ka\", greek = \"el\", gujarati = \"gu\", gurmukhi = \"pa\", han = \"zh\", hangul = \"ko\", hebrew = \"he\", kana = \"ja\", kannada = \"kn\", khmer = \"km\", lao = \"lo\", malayalam = \"ml\", myanmar = \"my\", odia = \"or\", sinhala = \"si\", tamil = \"ta\", telugu = \"te\", thai = \"th\"";

pub(super) const SECRET: &str = "sk-report-secret-0123456789";

/// The report on `text`, loaded as written, with the variables of `env`
/// set, as `check-config` makes it: with the count of the gateway keys and
/// credentials whose variable `serve` would miss.
pub(super) fn report_of(text: &str, env: &BTreeMap<String, String>) -> String {
    let config = load(text, "config.toml").unwrap();
    let unset = config
        .serving_problems(text, "config.toml", env)
        .iter()
        .filter(|problem| problem.kind == ConfigErrorKind::SecretNotSet)
        .count();
    report(&config, env, unset)
}

pub(super) fn set(names: &[&str]) -> BTreeMap<String, String> {
    names
        .iter()
        .map(|name| ((*name).to_owned(), SECRET.to_owned()))
        .collect()
}

/// The lines of `report` from the one that is `first`, without their
/// indentation, up to the next blank line.
pub(super) fn block<'a>(report: &'a str, first: &str) -> Vec<&'a str> {
    report
        .lines()
        .skip_while(|line| line.trim() != first)
        .take_while(|line| !line.is_empty())
        .map(str::trim)
        .collect()
}

/// One provider with one key and one chain with one step, then `more`.
pub(super) fn small(more: &str) -> String {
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

    let report = report_of(VALID, &set);

    assert_eq!(report, GOLDEN.replace("\r\n", "\n"));
}

/// The way out of a file with proxies: each proxy without its user name, the
/// proxy of an entry and of a key, and a warning for what others can read.
#[test]
fn the_report_shows_the_proxies_and_no_user_name() {
    let text = "[providers.groq]\ncredentials = [\"env:KEY_A\", \"env:KEY_B\"]\n\
                proxy = \"office\"\nkey_proxies = { \"env:KEY_B\" = \"direct\" }\n\
                [network]\nproxy = \"abroad\"\n\
                [proxies.abroad]\nurl = \"socks5://10.0.0.7:1080\"\n\
                username = \"secret:ABROAD_USER\"\npassword = \"env:ABROAD_PASSWORD\"\n\
                [proxies.office]\nurl = \"http://proxy.example:3128\"\n\
                username = \"zq-user\"\n";
    let env = set(&["KEY_A", "KEY_B", "HTTPS_PROXY"]);

    let report = report_of(text, &env);

    let lines = block(&report, "[proxies] (2)");
    assert_eq!(
        lines[..9],
        [
            "[proxies] (2)",
            "abroad: socks5://10.0.0.7:1080",
            "username secret:ABROAD_USER is not set",
            "password env:ABROAD_PASSWORD is not set",
            "office: http://proxy.example:3128/",
            "username (set, not shown)",
            "[network]",
            "proxy = \"abroad\"",
            "[metrics]",
        ]
    );
    for line in [
        "env:KEY_A is set\n",
        "env:KEY_B is set, proxy = \"direct\"\n",
        "proxy = \"office\"\n",
        "\nWarning: proxy `abroad`: ",
        "ABROAD_PASSWORD\n",
    ] {
        assert!(report.contains(line), "{line}: {report}");
    }
    assert!(!report.contains("zq-user"), "{report}");
    assert!(!report.contains(SECRET), "{report}");
    // A named proxy is used in place of the environment's.
    assert!(!report.contains("HTTPS_PROXY"), "{report}");
}

/// What pass-through reaches, where it is on, and a warning for what it lets
/// an app do beyond speech.
#[test]
fn the_report_shows_pass_through_where_it_is_on() {
    let entry = |name: &str, more: &str| {
        format!("[providers.{name}]\ncredentials = [\"env:KEY_A\"]\n{more}\n")
    };
    let env = set(&["KEY_A"]);
    let plain = [
        entry("groq", ""),
        entry("deepgram", "passthrough = \"off\""),
    ];
    let report = report_of(&plain.concat(), &env);
    assert!(!report.contains("passthrough"), "{report}");
    assert!(!report.contains("Warning"), "{report}");

    let on = [
        entry("groq", "passthrough = \"all\""),
        entry("deepgram", "passthrough = \"speech\""),
        entry("gemini", "passthrough = \"speech\""),
        "[server.auth]\nenabled = false\n".to_owned(),
    ];
    let report = report_of(&on.concat(), &env);
    assert_eq!(report.matches("passthrough = \"speech\"\n").count(), 2);
    assert_eq!(report.matches("passthrough = \"all\"\n").count(), 1);
    for warning in [
        "\nWarning: provider `groq`: `passthrough = \"all\"` lets an app call every address",
        "\nWarning: provider `gemini`: Gemini makes speech and text",
        "\nWarning: authentication is off and pass-through is on: ",
    ] {
        assert!(report.contains(warning), "{warning}: {report}");
    }
    assert!(!report.contains("provider `deepgram`:"), "{report}");
}

/// With no proxy named, the report says which variables name one.
#[test]
fn the_report_names_the_environments_proxy_when_it_counts() {
    let env = set(&["KEY_A", "HTTPS_PROXY", "all_proxy"]);
    let lines_of = |more| {
        let report = report_of(&small(more), &env);
        assert!(!report.contains(SECRET), "{report}");
        block(&report, "[network]")
            .iter()
            .take_while(|line| !line.starts_with("[metrics"))
            .map(|line| (*line).to_owned())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        lines_of(""),
        [
            "[network]",
            "proxy not set: a proxy the environment names is used",
            "HTTPS_PROXY is set",
            "all_proxy is set",
        ]
    );
    assert_eq!(
        lines_of("[network]\nproxy = \"direct\"\n"),
        ["[network]", "proxy = \"direct\""]
    );
}

#[test]
fn the_report_holds_names_and_never_a_secret() {
    let names = [
        "SPEAKMUX_CHECK_FIXTURE_KEY_1",
        "SPEAKMUX_CHECK_FIXTURE_KEY_2",
        "SPEAKMUX_CHECK_FIXTURE_KEY_3",
        "SPEAKMUX_CHECK_FIXTURE_GATEWAY_KEY",
    ];

    let report = report_of(VALID, &set(&names));

    assert!(!report.contains(SECRET));
    for name in names {
        assert!(report.contains(&format!("env:{name} is set")), "{name}");
    }
}

#[test]
fn every_line_ends_with_a_line_feed_and_none_with_a_space() {
    let report = report_of(VALID, &set(&[]));

    assert!(report.ends_with('\n') && !report.contains('\r'));
    for line in report.lines() {
        assert_eq!(line, line.trim_end(), "trailing space");
    }
}

#[test]
fn a_default_value_has_no_mark() {
    let report = report_of(&small(""), &set(&[]));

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

    let report = report_of(&small(more), &set(&[]));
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
    let report_of = |text: &str| report_of(text, &set(&[]));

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

    let report = report_of(&small(more), &set(&[]));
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
    let report_of = |text: &str| report_of(text, &set(&[]));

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

    let report = report_of(&small(more), &set(&[]));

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

    let report = report_of(&small(more), &set(&[]));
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

    let report = report_of(text, &set(&["B"]));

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
    assert!(report.ends_with(
        "Environment variables not set (2 of 3): A, C\n`serve` will refuse to start while the \
         variables of 2 gateway keys and credentials are not set.\n"
    ));
}

#[test]
fn latency_is_in_use_when_a_step_or_a_provider_of_the_chain_has_the_strategy() {
    let unused = "(not used: no strategy of this chain is \"latency\")";
    let by_step = small("").replace(
        "targets = [\"groq/m\"]",
        "targets = [\"groq/m\"]\nstrategy = \"latency\"",
    );
    let by_provider = small("").replace("[chains.c]", "strategy = \"latency\"\n\n[chains.c]");

    assert!(report_of(&small(""), &set(&[])).contains(unused));
    assert!(!report_of(&by_step, &set(&[])).contains(unused));
    assert!(!report_of(&by_provider, &set(&[])).contains(unused));
}

/// Each side's list of models is shown as written, and the direct models
/// serve each on the side of its list.
#[test]
fn the_model_lists_of_a_provider_entry_are_listed_under_it() {
    let text = "[providers.local]\nkind = \"openai_compatible\"\n\
                base_url = \"http://127.0.0.1:1/v1\"\ncredentials = [\"env:A\"]\n\
                stt_models = [\"m-1\", \"org/m-2\"]\ntts_models = [\"m-1\"]\n";

    let listed = report_of(text, &set(&[]));

    assert_eq!(
        block(&listed, "local")[4..],
        [
            "credentials (1):",
            "env:A is not set",
            "stt_models (2):",
            "m-1",
            "org/m-2",
            "tts_models (1):",
            "m-1",
            "direct models (2):",
            "local/m-1 (stt, tts)",
            "local/org/m-2 (stt)",
        ]
    );
    assert!(!report_of(&small(""), &set(&[])).contains("_models"));
}

/// The models a request may name directly: those of the kind's manifest,
/// or of the side's list, each with the sides it serves.
#[test]
fn the_direct_models_of_an_entry_are_listed_under_it() {
    let groq = "[providers.groq]\ncredentials = [\"env:A\"]\n";
    let all = report_of(groq, &set(&[]));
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

    let chosen = format!("{groq}stt_models = [\"whisper-large-v3\"]\ntts_models = []\n");
    let one = report_of(&chosen, &set(&[]));
    assert_eq!(
        block(&one, "groq")[5..],
        [
            "stt_models (1):",
            "whisper-large-v3",
            "tts_models (0)",
            "direct models (1):",
            "groq/whisper-large-v3 (stt)"
        ]
    );

    let local = "[providers.local]\nkind = \"openai_compatible\"\n\
                 base_url = \"http://127.0.0.1:1/v1\"\ncredentials = [\"env:A\"]\n";
    let none = report_of(local, &set(&[]));
    assert_eq!(block(&none, "local").last(), Some(&"direct models (0)"));
}

/// A model that may be a secret pasted in the wrong place, such as one
/// with upper-case letters like a key, is never printed: neither in its
/// list nor among the direct models.
#[test]
fn a_model_that_may_be_a_secret_is_not_printed() {
    let key = "gsk_Zq81kLmNoPqRsTuVwXyZ0123456789abcdef";
    let text = format!(
        "[providers.local]\nkind = \"openai_compatible\"\n\
         base_url = \"http://127.0.0.1:1/v1\"\ncredentials = [\"env:A\"]\n\
         stt_models = [\"m-1\", \"{key}\"]\n"
    );

    let listed = report_of(&text, &set(&[]));

    assert!(!listed.contains("gsk_"), "{listed}");
    assert_eq!(
        block(&listed, "local")[6..],
        [
            "stt_models (2):",
            "m-1",
            "(a model not shown because it may be a secret)",
            "direct models (2):",
            "local/m-1 (stt)",
            "local/(a model not shown because it may be a secret) (stt)",
        ]
    );
}

/// A chain step's target prints its model the same way: a model that may
/// be a secret is replaced in the step too.
#[test]
fn a_step_target_whose_model_may_be_a_secret_is_not_printed() {
    let key = "gsk_Zq81kLmNoPqRsTuVwXyZ0123456789abcdef";
    let text = format!(
        "[providers.local]\nkind = \"openai_compatible\"\n\
         base_url = \"http://127.0.0.1:1/v1\"\ncredentials = [\"env:A\"]\n\
         stt_models = [\"m-1\", \"{key}\"]\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 1000\n\n\
         [[chains.listen.steps]]\ntargets = [\"local/{key}\", \"local/m-1\"]\n"
    );

    let report = report_of(&text, &set(&[]));

    assert!(!report.contains("gsk_"), "{report}");
    let lines: Vec<&str> = report.lines().map(str::trim).collect();
    assert!(
        lines.contains(&"local/(a model not shown because it may be a secret): 1 key (env:A)"),
        "{report}"
    );
    assert!(lines.contains(&"local/m-1: 1 key (env:A)"), "{report}");
}
