//! Secrets stay out of configuration values and out of error messages: a base
//! URL cannot carry one, and a name that may be a pasted key is not repeated.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use config_common::{CHAIN_BODY, STEP, chain, errors, single};
use speakmux_core::config::{
    ConfigErrorKind, MAX_SHOWN_NAME_LENGTH, SecretRef, SecretSource, TargetRef, is_entry_name,
    is_shown_name, load, write_private,
};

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
    let hex = "0123456789abcdef".repeat(4);
    let over = "k".repeat(33);
    let names = [KEY_SHAPED, &long, &hex, &over, "with.dot", "with space"];
    for name in names {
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
    let longest = "k".repeat(32);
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
    let over = "k".repeat(33);
    for name in [KEY_SHAPED, long.as_str(), over.as_str()] {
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
fn the_list_of_configured_providers_leaves_out_a_long_name_and_counts_it() {
    let hex = "0123456789abcdef".repeat(4);
    let target = chain(CHAIN_BODY, "targets = [\"nowhere/whisper\"]\n");
    let hidden = format!("[providers.{hex}]\ncredentials = [\"env:K\"]\n");

    let text = format!("{hidden}{target}");
    let error = single(&text, ConfigErrorKind::UnknownProvider, 9);
    assert!(error.message.contains("`groq`"), "{error}");
    assert!(error.message.contains("1 more"), "{error}");
    assert!(error.message.contains("too long to show"), "{error}");
    assert!(!printed(&text).contains(&hex));

    let text = format!(
        "{hidden}[chains.c]\n{CHAIN_BODY}[[chains.c.steps]]\ntargets = [\"nowhere/whisper\"]\n"
    );
    let error = single(&text, ConfigErrorKind::UnknownProvider, 7);
    assert!(error.message.contains("too long to show"), "{error}");
    assert!(!error.message.contains("more"), "{error}");
    assert!(!printed(&text).contains(&hex));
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

#[test]
fn a_name_is_shown_only_when_it_is_ordinary_and_short() {
    assert_eq!(MAX_SHOWN_NAME_LENGTH, 32);
    for shown in ["groq", "my_groq-2", &"a".repeat(32)] {
        assert!(is_shown_name(shown), "{shown}");
    }
    for hidden in ["", "Groq", "a.b", KEY_SHAPED, &"a".repeat(33)] {
        assert!(!is_shown_name(hidden), "{hidden}");
    }
    assert!(is_entry_name(&"a".repeat(33)), "still a valid name");
}

/// The code point of one character of every range of format characters a
/// model must not hold: the first and the last of each.
const FORMAT_CHARACTERS: [u32; 35] = [
    0xad, 0x600, 0x605, 0x61c, 0x6dd, 0x70f, 0x180e, 0x200b, 0x200f, 0x202a, 0x202e, 0x2060,
    0x2064, 0x2066, 0x206f, 0xfeff, 0xfff9, 0xfffb, 0x200d, 0x2062, 0x2069, 0x890, 0x891, 0x8e2,
    0x110bd, 0x110cd, 0x13430, 0x1343f, 0x1bca0, 0x1bca3, 0x1d173, 0x1d17a, 0xe0001, 0xe0020,
    0xe007f,
];

/// The code points next to those ranges, which a model may hold.
const NEIGHBOURS: [u32; 27] = [
    0xac, 0xae, 0x606, 0x61b, 0x61d, 0x6dc, 0x6de, 0x710, 0x180d, 0x2010, 0x2065, 0x2070, 0xfffc,
    0xe8, 0x88f, 0x892, 0x8e1, 0x8e3, 0x110bc, 0x110be, 0x110cc, 0x110ce, 0x1342f, 0x13440,
    0x1bc9f, 0x1bca4, 0x1d172,
];

fn characters(code_points: &[u32]) -> Vec<char> {
    code_points
        .iter()
        .map(|code_point| char::from_u32(*code_point).unwrap())
        .collect()
}

#[test]
fn a_model_with_an_invisible_tag_letter_is_not_a_target() {
    assert_eq!(TargetRef::parse("groq/whisper\u{E0061}"), None);
    assert!(TargetRef::parse("groq/whisper").is_some());
    for next_to_the_tags in [
        '\u{1d17b}',
        '\u{e0000}',
        '\u{e0002}',
        '\u{e001f}',
        '\u{e0080}',
    ] {
        let written = format!("groq/whisper{next_to_the_tags}");
        assert!(TargetRef::parse(&written).is_some(), "{next_to_the_tags:?}");
    }
}

#[test]
fn a_model_with_an_invisible_format_character_is_not_a_target() {
    for character in characters(&FORMAT_CHARACTERS) {
        for model in [
            format!("whisper{character}"),
            format!("{character}whisper"),
            format!("a/{character}/b"),
        ] {
            let written = format!("groq/{model}");
            assert_eq!(TargetRef::parse(&written), None, "{character:?}");

            let text = chain(CHAIN_BODY, &format!("targets = [\"{written}\"]\n"));
            let error = single(&text, ConfigErrorKind::InvalidTarget, 7);
            assert!(error.message.contains("invisible"), "{error}");
            assert!(!printed(&text).contains(character));
        }
    }
}

#[test]
fn a_model_may_hold_the_characters_next_to_the_format_ranges() {
    for character in characters(&NEIGHBOURS) {
        let written = format!("groq/whisper{character}v3");
        assert!(TargetRef::parse(&written).is_some(), "{character:?}");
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

/// Windows refuses to replace a file that another program has open.
#[test]
fn a_file_is_written_while_others_read_it() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("note.json");
    write_private(&path, b"0").unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let _ = std::fs::read(&path);
                }
            });
        }
        let written: Vec<_> = (1..=100)
            .map(|number: u32| write_private(&path, number.to_string().as_bytes()))
            .collect();
        done.store(true, Ordering::Relaxed);
        for result in written {
            result.unwrap();
        }
    });
    assert_eq!(std::fs::read(&path).unwrap(), b"100");
}
