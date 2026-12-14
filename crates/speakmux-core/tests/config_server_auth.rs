//! Gateway keys, what a file needs before it can be served, the loopback
//! rule, and the models a provider entry lists.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::collections::BTreeMap;

use config_common::single;
use speakmux_core::config::{ConfigErrorKind, MAX_MODEL_LENGTH, load};

const SECRET: &str = "sk-gateway-secret-0123456789";

/// Every reason `text`, which loads, could not be served, as `(kind, line)`
/// with the variables of `set` set.
fn serving(text: &str, set: &[&str]) -> Vec<(ConfigErrorKind, Option<usize>)> {
    let config = load(text, "config.toml").unwrap();
    let env: BTreeMap<String, String> = set
        .iter()
        .map(|name| ((*name).to_owned(), SECRET.to_owned()))
        .collect();
    let problems = config.serving_problems(text, "config.toml", &env);
    for problem in &problems {
        assert_eq!(problem.file.as_deref(), Some("config.toml"));
        assert!(!problem.to_string().contains(SECRET), "{problem}");
    }
    problems
        .iter()
        .map(|problem| (problem.kind, problem.position.map(|at| at.line)))
        .collect()
}

/// Whether a key is required is a question of serving, not of the file: a
/// file without gateway keys loads, so a file that shows only routing does.
#[test]
fn a_file_without_gateway_keys_loads() {
    for text in [
        "",
        "[retry]\nenabled = true\n",
        "[server.auth]\nenabled = true\n",
    ] {
        let config = load(text, "config.toml").unwrap();
        assert!(config.server.auth.enabled, "{text}");
        assert!(config.server.auth.keys.is_empty(), "{text}");
    }
}

#[test]
fn authentication_on_without_a_key_cannot_be_served() {
    // Nothing written: no place in the file to point at.
    assert_eq!(serving("", &[]), [(ConfigErrorKind::NoKeys, None)]);
    assert_eq!(
        serving("[retry]\nenabled = true\n", &[]),
        [(ConfigErrorKind::NoKeys, None)]
    );
    // The table only: at the table.
    assert_eq!(
        serving("[retry]\n\n[server.auth]\n", &[]),
        [(ConfigErrorKind::NoKeys, Some(3))]
    );
    // Written `enabled = true` without keys: at `enabled`.
    assert_eq!(
        serving("[retry]\n\n[server.auth]\nenabled = true\n", &[]),
        [(ConfigErrorKind::NoKeys, Some(4))]
    );
    // An empty list: at the list.
    assert_eq!(
        serving("[server.auth]\nenabled = true\nkeys = []\n", &[]),
        [(ConfigErrorKind::NoKeys, Some(3))]
    );
    let config = load("", "config.toml").unwrap();
    let problems = config.serving_problems("", "config.toml", &BTreeMap::<String, String>::new());
    assert!(
        problems[0].message.contains("keys = [\"env:NAME\"]"),
        "{}",
        problems[0]
    );
    assert!(
        problems[0].message.contains("enabled = false"),
        "{}",
        problems[0]
    );
}

#[test]
fn a_gateway_key_whose_variable_is_not_set_cannot_be_served() {
    let text =
        "[server.auth]\nkeys = [\n  \"env:GATE_A\",\n  \"env:GATE_B\",\n  \"env:GATE_C\",\n]\n";

    assert_eq!(
        serving(text, &["GATE_B"]),
        [
            (ConfigErrorKind::SecretNotSet, Some(3)),
            (ConfigErrorKind::SecretNotSet, Some(5)),
        ]
    );
    let config = load(text, "config.toml").unwrap();
    let env = BTreeMap::from([("GATE_A".to_owned(), "   ".to_owned())]);
    let problems = config.serving_problems(text, "config.toml", &env);
    assert!(problems[0].message.contains("`GATE_A`"), "{}", problems[0]);
    assert!(
        problems[0].message.contains("env:GATE_A"),
        "{}",
        problems[0]
    );
}

#[test]
fn a_file_that_can_be_served_has_no_serving_problem() {
    let keyed = "[server]\nlisten = \"0.0.0.0:8080\"\n\n[server.auth]\nkeys = [\"env:K\"]\n";
    assert_eq!(serving(keyed, &["K"]), []);
    // With authentication off, no key is needed, listed or not.
    assert_eq!(serving("[server.auth]\nenabled = false\n", &[]), []);
    assert_eq!(
        serving("[server.auth]\nenabled = false\nkeys = [\"env:K\"]\n", &[]),
        []
    );
}

#[test]
fn a_key_is_a_reference_and_is_never_repeated() {
    let text = format!("[server.auth]\nkeys = [\"env:GOOD\", \"{SECRET}\", \"env:9BAD\"]\n");

    let all = load(&text, "config.toml").unwrap_err();

    let kinds: Vec<_> = all.errors().iter().map(|error| error.kind).collect();
    assert_eq!(kinds, [ConfigErrorKind::InvalidSecretRef; 2]);
    for error in all.errors() {
        assert!(error.message.contains("`keys`"), "{error}");
        assert!(error.message.contains("env:NAME"), "{error}");
        assert!(!error.message.contains(SECRET) && !error.message.contains("9BAD"));
    }
    assert!(!all.to_string().contains(SECRET));
}

#[test]
fn a_key_listed_twice_is_an_error_at_the_second() {
    let text = "[server.auth]\nkeys = [\n  \"env:A\",\n  \"env:B\",\n  \"env:A\",\n]\n";

    let error = single(text, ConfigErrorKind::Duplicate, 5);

    assert!(error.message.contains("`keys`"), "{error}");
}

#[test]
fn authentication_off_is_allowed_on_a_loopback_address_only() {
    for allowed in [
        "127.0.0.1:8080",
        "127.0.0.2:8080",
        "[::1]:8080",
        "localhost:8080",
    ] {
        let text = format!("[server]\nlisten = \"{allowed}\"\n\n[server.auth]\nenabled = false\n");
        assert!(load(&text, "config.toml").is_ok(), "{allowed}");
    }
    for refused in ["0.0.0.0:8080", "[::]:8080", "192.0.2.1:8080"] {
        let text = format!("[server]\nlisten = \"{refused}\"\n\n[server.auth]\nenabled = false\n");
        let error = single(&text, ConfigErrorKind::AuthRequired, 2);
        assert_eq!(
            error.position.unwrap().column,
            10,
            "at the value of `listen`"
        );
        assert!(error.message.contains("loopback"), "{error}");
        assert!(error.message.contains("`listen`"), "{error}");
    }
    // With a key, any address will do.
    let keyed = "[server]\nlisten = \"0.0.0.0:8080\"\n\n[server.auth]\nkeys = [\"env:K\"]\n";
    assert!(load(keyed, "config.toml").is_ok());
}

/// Keys written while authentication is off are kept and not required.
#[test]
fn keys_may_be_listed_while_authentication_is_off() {
    let text = "[server.auth]\nenabled = false\nkeys = [\"env:K\"]\n";

    let config = load(text, "config.toml").unwrap();

    assert!(!config.server.auth.enabled);
    assert_eq!(config.server.auth.keys.len(), 1);
}

/// A provider entry with `models`.
fn provider_with_models(models: &str) -> String {
    format!(
        "[providers.local]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:1/v1\"\n\
         credentials = [\"env:K\"]\nmodels = [{models}]\n"
    )
}

#[test]
fn a_provider_entry_may_list_its_models() {
    let config = load(
        &provider_with_models("\"whisper-small\", \"org/tts-1\""),
        "config.toml",
    )
    .unwrap();

    assert_eq!(
        config.providers["local"].models,
        ["whisper-small", "org/tts-1"]
    );
    let none = load(
        "[providers.groq]\ncredentials = [\"env:K\"]\n",
        "config.toml",
    )
    .unwrap();
    assert!(none.providers["groq"].models.is_empty());
}

#[test]
fn a_model_follows_the_rule_for_the_model_of_a_target() {
    let long = "m".repeat(MAX_MODEL_LENGTH + 1);
    let at_limit = "m".repeat(MAX_MODEL_LENGTH);
    assert!(
        load(
            &provider_with_models(&format!("\"{at_limit}\"")),
            "config.toml"
        )
        .is_ok()
    );
    for refused in [
        "",
        "has space",
        "tab\\there",
        "org//model",
        "/model",
        "model/",
        "zero\\u200Bwidth",
        "control\\u0007",
        long.as_str(),
        "sk-secret with a space",
    ] {
        let text = provider_with_models(&format!("\"{refused}\""));
        let error = single(&text, ConfigErrorKind::InvalidModel, 5);
        assert!(error.message.contains("`models`"), "{error}");
        assert!(!error.message.contains("sk-secret"), "{error}");
    }
}

#[test]
fn a_model_listed_twice_is_an_error() {
    let text = provider_with_models("\"a\", \"b\", \"a\"");

    let error = single(&text, ConfigErrorKind::Duplicate, 5);

    assert!(error.message.contains("`models`"), "{error}");
}
