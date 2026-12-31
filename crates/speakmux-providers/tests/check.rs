//! What is wrong with a configuration file, and what may be a mistake, as
//! data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::{Position, load};
use speakmux_providers::check::{
    HIDDEN_MODEL, Problem, UNLISTED_MODEL, WRONG_SIDE, check, check_with, metrics_warnings,
    proxy_warnings,
};
use speakmux_providers::registry::{self, Sides};

fn env(names: &[&str]) -> BTreeMap<String, String> {
    names
        .iter()
        .map(|name| ((*name).to_owned(), "value".to_owned()))
        .collect()
}

fn at(line: usize, column: usize) -> Option<Position> {
    Some(Position { line, column })
}

const VALID: &str = "[server.auth]\nkeys = [\"env:GATE\"]\n\n[providers.groq]\n\
                     credentials = [\"env:GROQ\"]\n\n[chains.listen]\nkind = \"stt\"\n\
                     deadline_ms = 1000\n\n[[chains.listen.steps]]\n\
                     targets = [\"groq/whisper-large-v3\"]\n";

#[test]
fn a_valid_file_gives_its_configuration_and_the_variables_not_set() {
    let checked = check(VALID, "config.toml", &env(&["GROQ"])).unwrap();

    assert_eq!(checked.config.chains.len(), 1);
    assert_eq!(checked.unset.len(), 1);
    assert!(checked.unset[0].message.contains("GATE"));
}

#[test]
fn a_file_that_does_not_load_gives_each_problem_with_its_code_and_place() {
    let text = "[retry]\nmax_attempts = 0\n\n[chains.c]\nkind = \"sst\"\n";

    let problems = check(text, "config.toml", &env(&[])).unwrap_err();

    let codes: Vec<_> = problems
        .iter()
        .map(|problem| (problem.code, problem.position))
        .collect();
    assert_eq!(
        codes,
        [
            ("out_of_range", at(2, 16)),
            ("missing_key", at(4, 9)),
            ("no_steps", at(4, 9)),
            ("unknown_chain_kind", at(5, 8)),
        ]
    );
    assert_eq!(
        problems[0].printed("config.toml"),
        format!("config.toml:2:16: {}", problems[0].message)
    );
}

#[test]
fn what_the_registry_refuses_has_the_registrys_codes() {
    let text = "[server.auth]\nenabled = false\n\n[providers.local]\nkind = \"openai_compatible\"\n\
                credentials = [\"env:L\"]\n\n[providers.groq]\ncredentials = [\"env:G\"]\n\
                base_url = \"https://example.com\"\n";

    let problems = check(text, "config.toml", &env(&["L", "G"])).unwrap_err();

    let codes: Vec<_> = problems.iter().map(|problem| problem.code).collect();
    assert_eq!(codes, ["base_url_missing", "base_url_not_allowed"]);
    assert!(
        problems
            .iter()
            .all(|problem| !problem.message.contains("example.com"))
    );
}

#[test]
fn a_target_on_the_wrong_side_is_a_problem_at_its_place() {
    let only_stt = |kind: &str| {
        registry::sides(kind).map(|_| Sides {
            stt: true,
            tts: false,
        })
    };
    let text = "[server.auth]\nenabled = false\n\n[providers.groq]\ncredentials = [\"env:G\"]\n\n\
                [chains.speak]\nkind = \"tts\"\ndeadline_ms = 1000\n\n[[chains.speak.steps]]\n\
                targets = [\"groq/voice\"]\n";

    let problems = check_with(text, "config.toml", &env(&["G"]), &only_stt).unwrap_err();

    assert_eq!(
        problems,
        [Problem {
            position: at(12, 12),
            code: WRONG_SIDE,
            message: problems[0].message.clone(),
        }]
    );
    assert!(problems[0].message.contains("chain `speak`"));
}

#[test]
fn a_model_the_manifest_does_not_list_is_a_warning_once_per_chain_and_a_secret_is_not_shown() {
    let text = "[server.auth]\nenabled = false\n\n[providers.groq]\ncredentials = [\"env:G\"]\n\n\
                [chains.listen]\nkind = \"stt\"\ndeadline_ms = 1000\n\n[[chains.listen.steps]]\n\
                targets = [\"groq/whisper-9\", \"groq/gsk_0123456789abcdefghijklmnopqrstuv\"]\n\n\
                [[chains.listen.steps]]\ntargets = [\"groq/whisper-9\"]\n";
    let config = check(text, "config.toml", &env(&["G"])).unwrap().config;

    let warnings = speakmux_providers::check::warnings(&config);

    assert_eq!(warnings.len(), 2);
    assert!(
        warnings
            .iter()
            .all(|warning| warning.code == UNLISTED_MODEL)
    );
    assert!(warnings.iter().all(|warning| warning.chain == "listen"));
    assert!(warnings[0].message.contains("groq/whisper-9"));
    assert!(warnings[1].message.contains(HIDDEN_MODEL));
    assert!(!warnings[1].message.contains("gsk_"));
}

#[test]
fn a_header_that_crosses_a_network_unencrypted_is_a_warning() {
    let warned = |on: bool, endpoint: &str, headers: &str| {
        let text = format!(
            "[metrics]\nenabled = {on}\n[metrics.otlp]\nendpoint = \"{endpoint}\"\n{headers}"
        );
        metrics_warnings(&load(&text, "config.toml").unwrap()).len()
    };
    let headers = "headers = { a = \"env:K\" }\n";
    assert_eq!(warned(true, "http://otel.example:4318", headers), 1);
    assert_eq!(warned(false, "http://otel.example:4318", headers), 0);
    assert_eq!(warned(true, "http://otel.example:4318", ""), 0);
    assert_eq!(warned(true, "https://otel.example", headers), 0);
    assert_eq!(warned(true, "http://127.0.0.1:4318", headers), 0);
}

#[test]
fn a_proxy_that_others_can_read_is_a_warning() {
    let text = "[proxies.home]\nurl = \"http://127.0.0.1:3128\"\nusername = \"u\"\n\
                password = \"env:PW\"\n\
                [proxies.open]\nurl = \"http://open.example\"\n\
                [proxies.plain]\nurl = \"socks5://plain.example\"\nusername = \"u\"\n\
                password = \"env:PW\"\n\
                [proxies.sealed]\nurl = \"https://sealed.example\"\nusername = \"u\"\n\
                password = \"env:PW\"\n\
                [providers.around]\nkind = \"openai_compatible\"\n\
                base_url = \"http://speech.example/v1\"\ncredentials = [\"env:K\"]\n\
                proxy = \"direct\"\n\
                [providers.near]\nkind = \"openai_compatible\"\n\
                base_url = \"http://speech.example/v1\"\ncredentials = [\"env:K\", \"env:L\"]\n\
                key_proxies = { \"env:L\" = \"open\" }\n\
                [providers.safe]\nkind = \"openai_compatible\"\n\
                base_url = \"https://speech.example/v1\"\ncredentials = [\"env:K\"]\n\
                proxy = \"open\"\n";

    let warnings = proxy_warnings(&load(text, "config.toml").unwrap());

    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].starts_with("proxy `plain`: "), "{warnings:?}");
    assert!(warnings[1].starts_with("provider `near`: "), "{warnings:?}");
    assert!(warnings[1].contains("proxy `open`"), "{warnings:?}");
}

#[test]
fn a_voice_agent_may_name_only_a_model_that_works_on_its_side() {
    let agent = |listen: &str, speak: &str| {
        format!(
            "{VALID}\n[agents.a]\nlisten = \"{listen}\"\nspeak = \"{speak}\"\nvoice = \"troy\"\n\
             llm = {{ base_url = \"https://llm.example/v1\", model = \"m\" }}\n"
        )
    };
    let speaks = "groq/canopylabs/orpheus-v1-english";
    let hears = "groq/whisper-large-v3";
    let env = env(&["GATE", "GROQ"]);

    assert!(check(&agent(hears, speaks), "config.toml", &env).is_ok());

    let problems = check(&agent(speaks, hears), "config.toml", &env).unwrap_err();
    let codes: Vec<_> = problems.iter().map(|problem| problem.code).collect();
    assert_eq!(codes, [WRONG_SIDE, WRONG_SIDE], "{problems:?}");
    assert!(problems[0].message.contains("agent `a`"), "{problems:?}");
}
