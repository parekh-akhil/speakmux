//! Secrets stay out of configuration values and out of error messages: a base
//! URL cannot carry one, and a name that may be a pasted key is not repeated.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::collections::BTreeMap;

use config_common::{CHAIN_BODY, STEP, chain, errors, single};
use speakmux_core::config::{ConfigErrorKind, SecretRef, SecretSource, is_entry_name, load};

/// A name shaped like a key: mixed case, so not an ordinary name.
const KEY_SHAPED: &str = "gsk_Live0123456789abcdefABCDEF";

/// The text every hidden name is replaced by.
const NOT_SHOWN: &str = "not shown because it may be a secret";

fn provider_with_base_url(base_url: &str) -> String {
    format!("[providers.host]\nbase_url = \"{base_url}\"\ncredentials = [\"env:K\"]\n")
}

/// Every way an error can be printed.
fn printed(text: &str) -> String {
    let all = load(text, "config.toml").unwrap_err();
    format!("{all}\n{all:?}")
}

#[test]
fn a_base_url_with_a_secret_part_is_rejected_without_repeating_it() {
    let cases = [
        (
            "https://zqxuser:hunter2@example.com/v1",
            vec!["a user name", "a password"],
        ),
        ("https://zqxuser@example.com/v1", vec!["a user name"]),
        ("https://:hunter2@example.com/v1", vec!["a password"]),
        ("https://example.com/v1?key=hunter2", vec!["a query"]),
        ("https://example.com/v1#hunter2", vec!["a fragment"]),
        (
            "http://zqxuser:hunter2@example.com/v1?zqxuser=hunter2#hunter2",
            vec!["a user name", "a password", "a query", "a fragment"],
        ),
    ];
    for (bad, named) in cases {
        let text = provider_with_base_url(bad);
        let error = single(&text, ConfigErrorKind::InvalidUrl, 2);

        assert_eq!(error.position.map(|at| at.column), Some(12), "{bad}");
        assert!(error.message.contains("base_url"), "{error}");
        for part in named {
            assert!(error.message.contains(part), "{bad}: {error}");
        }
        let printed = printed(&text);
        for secret in ["hunter2", "zqxuser", "example.com"] {
            assert!(!printed.contains(secret), "{printed}");
        }
    }
}

#[test]
fn a_base_url_needs_http_or_https_and_a_host() {
    let bad = [
        "ftp://example.com/v1",
        "ws://example.com/v1",
        "file:///srv/models",
        "example.com/v1",
        "//example.com/v1",
        "http://",
        "https://:8080/v1",
        "",
    ];
    for bad in bad {
        let error = single(&provider_with_base_url(bad), ConfigErrorKind::InvalidUrl, 2);

        assert!(error.message.contains("`http://`"), "{bad}: {error}");
        assert!(error.message.contains("`https://`"), "{bad}: {error}");
        assert!(error.message.contains("host"), "{bad}: {error}");
        assert!(!error.message.contains("example"), "{bad}: {error}");
    }
}

#[test]
fn a_base_url_with_a_port_and_a_path_loads() {
    for good in [
        "https://api.example.com/openai/v1",
        "http://127.0.0.1:8000/v1/",
        "http://[::1]:9000",
        "https://example.com",
    ] {
        let config = load(&provider_with_base_url(good), "config.toml").unwrap();
        let url = config.providers["host"].base_url.as_ref().unwrap();

        assert!(url.as_str().starts_with(good), "{good}: {url}");
        assert_eq!(url.username(), "");
        assert_eq!(url.password(), None);
        assert_eq!(url.query(), None);
        assert_eq!(url.fragment(), None);
    }
}

#[test]
fn an_unknown_key_that_may_be_a_secret_is_not_repeated() {
    let long = "k".repeat(65);
    for name in [KEY_SHAPED, long.as_str(), "with.dot", "with space"] {
        let step = format!("targets = [\"groq/whisper\"]\n\"{name}\" = 1\n");
        let cases = [
            // At the top of the file.
            (format!("\"{name}\" = 1\n"), 1, "providers"),
            // In a provider.
            (
                format!("[providers.groq]\ncredentials = [\"env:K\"]\n\"{name}\" = \"x\"\n"),
                3,
                "credentials",
            ),
            // In a section.
            (format!("[retry]\n\"{name}\" = 1\n"), 2, "max_attempts"),
            // In a chain and in a step.
            (
                chain(&format!("{CHAIN_BODY}\"{name}\" = 1\n"), STEP),
                6,
                "deadline_ms",
            ),
            (chain(CHAIN_BODY, &step), 8, "targets"),
        ];
        for (text, line, allowed) in cases {
            let error = single(&text, ConfigErrorKind::UnknownKey, line);

            assert!(error.message.contains(NOT_SHOWN), "{error}");
            assert!(error.message.contains(allowed), "{error}");
            assert!(!printed(&text).contains(name), "{error}");
        }
    }
}

#[test]
fn an_unknown_key_with_an_ordinary_name_is_repeated() {
    let longest = "k".repeat(64);
    for name in ["attempts", "max-tries", "retry_2", longest.as_str()] {
        let error = single(
            &format!("[retry]\n{name} = 1\n"),
            ConfigErrorKind::UnknownKey,
            2,
        );

        assert!(error.message.contains(&format!("`{name}`")), "{error}");
        assert!(!error.message.contains(NOT_SHOWN), "{error}");
        assert!(error.message.contains("max_attempts"), "{error}");
    }
}

#[test]
fn a_target_whose_provider_part_may_be_a_secret_does_not_repeat_it() {
    let long = "k".repeat(65);
    for name in [KEY_SHAPED, long.as_str()] {
        let text = chain(CHAIN_BODY, &format!("targets = [\"{name}/whisper\"]\n"));
        let error = single(&text, ConfigErrorKind::UnknownProvider, 7);

        assert!(error.message.contains(NOT_SHOWN), "{error}");
        assert!(error.message.contains("`groq`"), "{error}");
        assert!(!printed(&text).contains(name), "{error}");
    }
}

#[test]
fn the_list_of_configured_providers_leaves_out_a_name_that_may_be_a_secret() {
    let text = format!(
        "[providers.\"{KEY_SHAPED}\"]\ncredentials = [\"env:K\"]\n{}",
        chain(CHAIN_BODY, "targets = [\"nowhere/whisper\"]\n")
    );
    let found = errors(&text);

    let kinds: Vec<_> = found.iter().map(|error| error.kind).collect();
    assert_eq!(
        kinds,
        [
            ConfigErrorKind::InvalidName,
            ConfigErrorKind::UnknownProvider
        ]
    );
    assert!(found[1].message.contains("`nowhere`"), "{}", found[1]);
    assert!(found[1].message.contains("`groq`"), "{}", found[1]);
    assert!(!printed(&text).contains(KEY_SHAPED));
}

#[test]
fn a_kind_or_a_model_that_breaks_its_rule_is_not_repeated() {
    let text = format!("[providers.groq]\nkind = \"{KEY_SHAPED}\"\ncredentials = [\"env:K\"]\n");
    let error = single(&text, ConfigErrorKind::InvalidName, 2);
    assert!(error.message.contains("kind"), "{error}");
    assert!(!printed(&text).contains(KEY_SHAPED));

    let text = chain(
        CHAIN_BODY,
        &format!("targets = [\"groq/{KEY_SHAPED} pasted\"]\n"),
    );
    single(&text, ConfigErrorKind::InvalidTarget, 7);
    assert!(!printed(&text).contains(KEY_SHAPED));
}

#[test]
fn is_entry_name_follows_the_rule_for_names() {
    for good in ["groq", "groq-2", "my_groq", "2nd", &"a".repeat(64)] {
        assert!(is_entry_name(good), "{good}");
    }
    for bad in [
        "",
        "Groq",
        "a.b",
        "a b",
        "a/b",
        "gr\u{f8}q",
        &"a".repeat(65),
    ] {
        assert!(!is_entry_name(bad), "{bad}");
    }
}

/// What `Debug` of a configuration may show, and what it never can.
///
/// It shows every text the schema takes as written: the names of providers
/// and chains, a provider's kind, the scheme, host, port and path of a base
/// URL, the name of each referenced variable, and each model. None of those
/// is a place for a secret, and the parts of a URL that are (user name,
/// password, query, fragment) do not load. It never shows the value of a
/// variable, because no configuration value holds one.
#[test]
fn debug_of_a_config_shows_what_was_written_and_no_secret() {
    let text = "\
[providers.zq-entry]
kind = \"zq_kind\"
base_url = \"https://zq-host.example:8443/zq-path\"
credentials = [\"env:ZQ_VARIABLE\"]

[chains.zq-chain]
kind = \"tts\"
deadline_ms = 1000

[[chains.zq-chain.steps]]
targets = [\"zq-entry/zq-vendor/zq-model\"]
";
    let config = load(text, "config.toml").unwrap();
    let env: BTreeMap<String, String> =
        BTreeMap::from([("ZQ_VARIABLE".to_owned(), "zq-secret-value".to_owned())]);
    let reference = &config.providers["zq-entry"].credentials[0];
    let credential = reference.resolve(&env).unwrap();

    let debug = format!("{config:?} {credential:?} {reference:?}");

    for shown in [
        "zq-entry",
        "zq_kind",
        "zq-host.example",
        "8443",
        "/zq-path",
        "env:ZQ_VARIABLE",
        "zq-chain",
        "zq-vendor/zq-model",
    ] {
        assert!(debug.contains(shown), "{shown}: {debug}");
    }
    assert!(!debug.contains("zq-secret-value"), "{debug}");
}

#[test]
fn is_set_says_whether_a_variable_has_a_value_without_giving_it() {
    let env: BTreeMap<String, String> = BTreeMap::from([
        ("SET".to_owned(), "value".to_owned()),
        ("EMPTY".to_owned(), String::new()),
        ("BLANK".to_owned(), " \n".to_owned()),
    ]);

    assert!(env.is_set("SET"));
    assert!(!env.is_set("EMPTY"));
    assert!(!env.is_set("BLANK"));
    assert!(!env.is_set("MISSING"));

    for (name, expected) in [
        ("SET", true),
        ("EMPTY", false),
        ("BLANK", false),
        ("MISSING", false),
    ] {
        let reference = SecretRef::parse(&format!("env:{name}")).unwrap();
        assert_eq!(reference.is_set(&env), expected, "{name}");
        // `is_set` and `resolve` agree on what counts as set.
        assert_eq!(reference.resolve(&env).is_ok(), expected, "{name}");
    }
}
