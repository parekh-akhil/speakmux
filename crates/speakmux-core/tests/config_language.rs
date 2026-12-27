//! `[language]` and `[language.scripts]`, and the rules for a language code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use config_common::{errors, single};
use speakmux_core::config::{
    ByLanguage, ConfigErrorKind, LanguageConfig, Script, is_language_code, load, same_language,
};

fn scripts(config: &LanguageConfig) -> Vec<(Script, &str)> {
    config
        .scripts
        .iter()
        .map(|(script, code)| (*script, code.as_str()))
        .collect()
}

#[test]
fn the_defaults_are_those_of_the_decision_record() {
    let config = load("", "config.toml").unwrap().language;

    assert_eq!(config, LanguageConfig::default());
    assert!(config.detect);
    assert!(config.enforce);
    assert_eq!(config.min_share_percent, 20);
    // Every script but the two that write several languages with many
    // speakers each.
    let named: Vec<Script> = scripts(&config)
        .into_iter()
        .map(|(script, _)| script)
        .collect();
    let usual: Vec<Script> = Script::ALL
        .into_iter()
        .filter(|script| !matches!(script, Script::Arabic | Script::Cyrillic))
        .collect();
    assert_eq!(named, usual);
    for pair in [
        (Script::Devanagari, "hi"),
        (Script::Han, "zh"),
        (Script::Kana, "ja"),
        (Script::Thai, "th"),
    ] {
        assert!(scripts(&config).contains(&pair), "{pair:?}");
    }
    assert_eq!(
        config.fields(),
        [
            ("detect", "true".to_owned()),
            ("enforce", "true".to_owned()),
            ("min_share_percent", "20".to_owned()),
        ]
    );
}

#[test]
fn the_switches_and_the_share_are_read() {
    let config = load(
        "[language]\ndetect = false\nenforce = false\nmin_share_percent = 1\n",
        "config.toml",
    )
    .unwrap()
    .language;

    assert!(!config.detect);
    assert!(!config.enforce);
    assert_eq!(config.min_share_percent, 1);
    assert_eq!(
        config.scripts,
        LanguageConfig::default().scripts,
        "the scripts keep their default"
    );
    assert_eq!(
        load("[language]\nmin_share_percent = 100\n", "config.toml")
            .unwrap()
            .language
            .min_share_percent,
        100
    );
}

#[test]
fn a_share_out_of_range_is_refused() {
    for value in [
        "0",
        "101",
        "-1",
        "9223372036854775807",
        "99999999999999999999",
    ] {
        let error = single(
            &format!("[language]\nmin_share_percent = {value}\n"),
            ConfigErrorKind::OutOfRange,
            2,
        );
        assert!(error.message.contains("1 to 100"), "{error}");
    }
    for value in ["\"20\"", "20.5", "true"] {
        single(
            &format!("[language]\nmin_share_percent = {value}\n"),
            ConfigErrorKind::WrongType,
            2,
        );
    }
}

#[test]
fn the_scripts_written_replace_the_default() {
    let config = load(
        "[language.scripts]\narabic = \"ar\"\ntamil = \"ta-IN\"\n",
        "config.toml",
    )
    .unwrap()
    .language;

    assert_eq!(
        scripts(&config),
        [(Script::Arabic, "ar"), (Script::Tamil, "ta-IN")]
    );
}

#[test]
fn scripts_written_empty_leave_no_script_known() {
    for text in ["[language.scripts]\n", "[language]\nscripts = {}\n"] {
        let config = load(text, "config.toml").unwrap().language;
        assert!(config.scripts.is_empty(), "{text}");
        assert!(config.detect, "the other fields keep their defaults");
    }
}

#[test]
fn all_script_names_are_known_and_in_order_of_name() {
    let names = [
        "arabic",
        "armenian",
        "bengali",
        "cyrillic",
        "devanagari",
        "ethiopic",
        "georgian",
        "greek",
        "gujarati",
        "gurmukhi",
        "han",
        "hangul",
        "hebrew",
        "kana",
        "kannada",
        "khmer",
        "lao",
        "malayalam",
        "myanmar",
        "odia",
        "sinhala",
        "tamil",
        "telugu",
        "thai",
    ];
    let text: String = std::iter::once("[language.scripts]\n".to_owned())
        .chain(names.iter().rev().map(|name| format!("{name} = \"xx\"\n")))
        .collect();

    let config = load(&text, "config.toml").unwrap().language;

    let found: Vec<&str> = config.scripts.keys().map(|script| script.name()).collect();
    assert_eq!(found, names);
    assert_eq!(Script::ALL.map(Script::name), names);
    assert_eq!(Script::Odia.to_string(), "odia");
    for script in Script::ALL {
        assert_eq!(Script::from_name(script.name()), Some(script));
    }
    assert_eq!(Script::from_name("latin"), None);
    assert_eq!(Script::from_name("Arabic"), None);
}

#[test]
fn an_unknown_script_is_refused_and_listed_names_are_shown() {
    let error = single(
        "[language.scripts]\nlatin = \"en\"\n",
        ConfigErrorKind::UnknownScript,
        2,
    );
    assert!(error.message.contains("`latin`"), "{error}");
    assert!(error.message.contains("devanagari"), "{error}");

    let secret = "SK-Secret0123456789ABCDEF";
    let error = single(
        &format!("[language.scripts]\n\"{secret}\" = \"en\"\n"),
        ConfigErrorKind::UnknownScript,
        2,
    );
    assert!(!error.message.contains(secret), "{error}");
    single(
        "[language.scripts]\nDevanagari = \"hi\"\n",
        ConfigErrorKind::UnknownScript,
        2,
    );
}

#[test]
fn a_code_of_a_script_must_have_the_form_of_a_code() {
    let secret = "gsk_Zq81kLmNoPqRsTuVwXyZ0123456789abcdef";
    for code in ["h", "hi_IN", "", secret] {
        let error = single(
            &format!("[language.scripts]\ndevanagari = \"{code}\"\n"),
            ConfigErrorKind::InvalidLanguage,
            2,
        );
        assert!(!error.message.contains(secret), "{error}");
    }
    single(
        "[language.scripts]\ndevanagari = 5\n",
        ConfigErrorKind::WrongType,
        2,
    );
}

#[test]
fn problems_of_the_tables_are_found_in_one_pass() {
    let found = errors(
        "[language]\nmin_share_percent = 0\n\n[language.scripts]\nlatin = \"en\"\ntamil = \"t\"\n",
    );

    let kinds: Vec<_> = found.iter().map(|error| error.kind).collect();
    assert_eq!(
        kinds,
        [
            ConfigErrorKind::OutOfRange,
            ConfigErrorKind::UnknownScript,
            ConfigErrorKind::InvalidLanguage
        ]
    );
}

#[test]
fn unknown_keys_of_the_tables_are_refused() {
    single(
        "[language]\ndetects = true\n",
        ConfigErrorKind::UnknownKey,
        2,
    );
    single("[language]\nscript = {}\n", ConfigErrorKind::UnknownKey, 2);
}

#[test]
fn the_form_of_a_language_code() {
    let longest = "abcdefgh-xxxxxxxx-yyyyyyyy-zzzzzz-w";
    assert_eq!(longest.chars().count(), 35);
    for code in [
        "hi",
        "HI",
        "hi-IN",
        "zh-Hans-CN",
        "es-419",
        "sr-Latn-RS",
        "abcdefgh",
        "ab-12345678",
        "en-a-b-c",
        "abcdefgh-xxxxxxxx-yyyyyyyy-zzzzzzzz",
        longest,
    ] {
        assert!(is_language_code(code), "{code}");
    }
    let too_long = "abcdefgh-xxxxxxxx-yyyyyyyy-zzzzzz-ww";
    assert_eq!(too_long.chars().count(), 36);
    for code in [
        "",
        "h",
        "h1",
        "1h",
        "abcdefghi",
        "hi-",
        "-hi",
        "hi--IN",
        "hi_IN",
        "hi IN",
        "hi-123456789",
        "hi-\u{e9}",
        "h\u{e9}",
        "\u{200b}hi",
        "hi\n",
        too_long,
    ] {
        assert!(!is_language_code(code), "{code:?}");
    }
}

#[test]
fn a_table_by_language_finds_the_whole_code_then_the_first_part_only() {
    let table: ByLanguage<u8> = [
        ("hi".to_owned(), 1),
        ("pt-BR".to_owned(), 2),
        ("EN".to_owned(), 3),
    ]
    .into_iter()
    .collect();

    assert_eq!(table.get("hi"), Some(&1));
    assert_eq!(table.get("HI"), Some(&1));
    assert_eq!(table.get("hi-IN"), Some(&1), "the first part finds a key");
    assert_eq!(table.get("hi-in-x"), Some(&1));
    assert_eq!(table.get("pt-br"), Some(&2));
    assert_eq!(
        table.get("pt"),
        None,
        "a key with a region is not found by its language"
    );
    assert_eq!(table.get("pt-PT"), None);
    assert_eq!(table.get("en-GB"), Some(&3));
    assert_eq!(table.get(""), None);
    assert_eq!(table.get("-"), None);
    assert_eq!(table.len(), 3);
    assert!(!table.is_empty());
    let written: Vec<&str> = table.iter().map(|(code, _)| code).collect();
    assert_eq!(
        written,
        ["EN", "hi", "pt-BR"],
        "by code, in the case written"
    );
}

#[test]
fn the_whole_code_is_tried_before_the_first_part() {
    let table: ByLanguage<u8> = [("hi".to_owned(), 1), ("hi-IN".to_owned(), 2)]
        .into_iter()
        .collect();

    assert_eq!(table.get("hi-in"), Some(&2));
    assert_eq!(table.get("hi-PK"), Some(&1));
    assert!(ByLanguage::<u8>::default().is_empty());
    assert_eq!(ByLanguage::<u8>::default().get("hi"), None);
}

#[test]
fn two_codes_are_one_language_when_their_first_parts_are_equal() {
    assert!(same_language("hi", "hi"));
    assert!(same_language("hi", "HI-in"));
    assert!(same_language("hi-IN", "hi"));
    assert!(same_language("hi-IN", "hi-US"));
    assert!(!same_language("hi", "gu"));
    assert!(!same_language("hi-IN", "gu-IN"));
    assert!(!same_language("hi", ""));
    assert!(!same_language("", ""), "nothing is no language");
}

#[test]
fn the_code_of_an_unknown_script_is_checked_too() {
    let found = errors("[language.scripts]\nlatin = \"h\"\n");

    let kinds: Vec<_> = found.iter().map(|error| error.kind).collect();
    assert_eq!(
        kinds,
        [
            ConfigErrorKind::UnknownScript,
            ConfigErrorKind::InvalidLanguage
        ]
    );
    let columns: Vec<_> = found
        .iter()
        .map(|error| error.position.unwrap().column)
        .collect();
    assert_eq!(columns, [1, 9]);
}
