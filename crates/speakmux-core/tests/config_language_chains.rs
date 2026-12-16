//! `default_voice`, `default_language` and `[chains.<name>.languages]`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use config_common::{PROVIDER, errors, single};
use speakmux_core::config::{Config, ConfigErrorKind, load};

/// The provider `groq` (lines 1 and 2) and a chain `speak` of the kind
/// `tts` (lines 3 to 8) whose table `body` holds. The chain's own tables
/// follow `tail`.
fn tts(body: &str, tail: &str) -> String {
    format!(
        "{PROVIDER}[chains.speak]\nkind = \"tts\"\ndeadline_ms = 1000\n{body}\
         [[chains.speak.steps]]\ntargets = [\"groq/m\"]\n{tail}"
    )
}

/// A chain `other` of the kind `kind`, then `tail`.
fn other(kind: &str, tail: &str) -> String {
    format!(
        "[chains.other]\nkind = \"{kind}\"\ndeadline_ms = 1000\n{tail}\
         [[chains.other.steps]]\ntargets = [\"groq/m\"]\n"
    )
}

fn loaded(text: &str) -> Config {
    load(text, "config.toml").unwrap()
}

#[test]
fn a_chain_without_them_has_no_default_voice_no_language_and_no_languages() {
    let config = loaded(&tts("", ""));

    let chain = &config.chains["speak"];
    assert_eq!(chain.default_voice, None);
    assert_eq!(chain.default_language, None);
    assert!(chain.languages.is_empty());
}

#[test]
fn a_chain_of_text_to_speech_may_set_each_of_them() {
    let text = format!(
        "{}{}",
        tts(
            "default_voice = \"narrator\"\ndefault_language = \"en-GB\"\n",
            "\n[chains.speak.languages]\nar = \"other\"\n\"HI-in\" = \"other\"\n"
        ),
        other("tts", "")
    );

    let chain = &loaded(&text).chains["speak"];

    assert_eq!(chain.default_voice.as_deref(), Some("narrator"));
    assert_eq!(chain.default_language.as_deref(), Some("en-GB"));
    assert_eq!(chain.languages.get("ar").map(String::as_str), Some("other"));
    assert_eq!(
        chain.languages.get("hi-IN").map(String::as_str),
        Some("other")
    );
    assert_eq!(chain.languages.get("fr"), None);
}

#[test]
fn the_chain_of_a_language_may_be_written_after_the_chain_that_names_it() {
    let text = format!(
        "{}{}",
        other("tts", ""),
        tts("", "\n[chains.speak.languages]\nar = \"other\"\n")
    );

    assert_eq!(loaded(&text).chains["speak"].languages.len(), 1);
}

#[test]
fn a_chain_of_speech_to_text_may_name_chains_of_its_kind() {
    let text = format!(
        "{}{}",
        other("stt", ""),
        "[chains.main]\nkind = \"stt\"\ndeadline_ms = 1000\n\
         [[chains.main.steps]]\ntargets = [\"groq/m\"]\n[chains.main.languages]\nar = \"other\"\n"
    );

    let config = loaded(&format!("{PROVIDER}{text}"));

    assert_eq!(config.chains["main"].languages.len(), 1);
}

#[test]
fn an_empty_languages_table_is_the_same_as_none() {
    let text = format!(
        "{}{}",
        tts("", "\n[chains.speak.languages]\n"),
        other("tts", "[chains.other.languages]\n")
    );
    let config = loaded(&text);

    assert!(config.chains["speak"].languages.is_empty());
    assert!(config.chains["other"].languages.is_empty());

    // So a chain whose table is empty may be named.
    let named = format!(
        "{}{}",
        tts("", "\n[chains.speak.languages]\nar = \"other\"\n"),
        other("tts", "[chains.other.languages]\n")
    );
    loaded(&named);
}

#[test]
fn default_voice_and_default_language_are_refused_on_a_chain_of_speech_to_text() {
    for key in ["default_voice = \"v\"", "default_language = \"en\""] {
        let text = format!(
            "{PROVIDER}[chains.c]\nkind = \"stt\"\ndeadline_ms = 1000\n{key}\n\
             [[chains.c.steps]]\ntargets = [\"groq/m\"]\n"
        );
        let error = single(&text, ConfigErrorKind::WrongChainKind, 6);
        assert!(error.message.contains("text to speech"), "{error}");
        assert!(!error.message.contains("\"v\""), "{error}");
    }
}

#[test]
fn a_default_voice_follows_the_rule_for_a_voice() {
    let long = "v".repeat(201);
    for voice in ["", "  ", "a\\tb", "a\\u200Bb", long.as_str()] {
        let error = single(
            &tts(&format!("default_voice = \"{voice}\"\n"), ""),
            ConfigErrorKind::InvalidVoice,
            6,
        );
        assert!(!error.message.contains(&long), "{error}");
    }
    loaded(&tts("default_voice = \"Anna Maria\"\n", ""));
    single(
        &tts("default_voice = 5\n", ""),
        ConfigErrorKind::WrongType,
        6,
    );
}

#[test]
fn a_default_language_follows_the_form_of_a_code() {
    let secret = "gsk_Zq81kLmNoPqRsTuVwXyZ0123456789abcdef";
    for code in ["", "h", "hi_IN", secret] {
        let error = single(
            &tts(&format!("default_language = \"{code}\"\n"), ""),
            ConfigErrorKind::InvalidLanguage,
            6,
        );
        assert!(!error.message.contains(secret), "{error}");
    }
}

#[test]
fn a_language_that_names_no_chain_is_refused_and_a_secret_is_not_repeated() {
    let error = single(
        &tts("", "\n[chains.speak.languages]\nar = \"missing\"\n"),
        ConfigErrorKind::UnknownChain,
        10,
    );
    assert!(error.message.contains("`missing`"), "{error}");
    assert!(
        error.message.contains("speak"),
        "the chains there are: {error}"
    );

    let secret = "SK-Secret0123456789ABCDEF";
    let error = single(
        &tts(
            "",
            &format!("\n[chains.speak.languages]\nar = \"{secret}\"\n"),
        ),
        ConfigErrorKind::UnknownChain,
        10,
    );
    assert!(!error.message.contains(secret), "{error}");
}

#[test]
fn a_language_that_names_a_chain_of_the_other_kind_is_refused() {
    let text = format!(
        "{}{}",
        tts("", "\n[chains.speak.languages]\nar = \"other\"\n"),
        other("stt", "")
    );

    let error = single(&text, ConfigErrorKind::WrongChainKind, 10);

    assert!(error.message.contains("kind"), "{error}");
}

#[test]
fn a_chain_of_speech_to_text_naming_a_chain_of_text_to_speech_is_refused() {
    let text = format!(
        "{PROVIDER}[chains.main]\nkind = \"stt\"\ndeadline_ms = 1000\n\
         [[chains.main.steps]]\ntargets = [\"groq/m\"]\n[chains.main.languages]\nar = \"other\"\n{}",
        other("tts", "")
    );

    single(&text, ConfigErrorKind::WrongChainKind, 9);
}

#[test]
fn a_language_that_names_its_own_chain_is_refused() {
    let error = single(
        &tts("", "\n[chains.speak.languages]\nar = \"speak\"\n"),
        ConfigErrorKind::NestedLanguageChain,
        10,
    );

    assert!(error.message.contains("itself"), "{error}");
}

#[test]
fn a_language_that_names_a_chain_with_languages_of_its_own_is_refused() {
    let text = format!(
        "{}{}",
        tts("", "\n[chains.speak.languages]\nar = \"other\"\n"),
        other("tts", "[chains.other.languages]\nhi = \"speak\"\n")
    );

    let found = errors(&text);

    let kinds: Vec<_> = found.iter().map(|error| error.kind).collect();
    assert_eq!(
        kinds,
        [
            ConfigErrorKind::NestedLanguageChain,
            ConfigErrorKind::NestedLanguageChain
        ],
        "each of the two names a chain that has languages: {found:?}"
    );
    assert!(found[0].message.contains("languages"), "{}", found[0]);
}

#[test]
fn a_language_code_of_the_wrong_form_is_refused_in_a_chain() {
    let text = format!(
        "{}{}",
        tts("", "\n[chains.speak.languages]\n\"hi_IN\" = \"other\"\n"),
        other("tts", "")
    );

    let error = single(&text, ConfigErrorKind::InvalidLanguage, 10);

    assert!(!error.message.contains("hi_IN"), "{error}");
}

#[test]
fn a_code_twice_in_another_case_is_refused_in_a_chain() {
    let text = format!(
        "{}{}",
        tts(
            "",
            "\n[chains.speak.languages]\nhi = \"other\"\nHI = \"other\"\n"
        ),
        other("tts", "")
    );

    let error = single(&text, ConfigErrorKind::Duplicate, 11);

    assert!(error.message.contains("case"), "{error}");
}

#[test]
fn a_chain_whose_own_error_is_reported_is_not_reported_again() {
    // `other` has no `kind`: that is the one error.
    let text = format!(
        "{}[chains.other]\ndeadline_ms = 1000\n[[chains.other.steps]]\ntargets = [\"groq/m\"]\n",
        tts("", "\n[chains.speak.languages]\nar = \"other\"\n")
    );

    let error = single(&text, ConfigErrorKind::MissingKey, 11);

    assert!(error.message.contains("kind"), "{error}");
}

#[test]
fn a_chain_has_no_table_of_default_voices() {
    single(
        &tts("", "\n[chains.speak.voices]\n"),
        ConfigErrorKind::UnknownKey,
        9,
    );
}

/// The kinds of every error of `text`, with the line and column of each.
fn found(text: &str) -> Vec<(ConfigErrorKind, usize, usize)> {
    errors(text)
        .iter()
        .map(|error| {
            let at = error.position.unwrap();
            (error.kind, at.line, at.column)
        })
        .collect()
}

fn with_languages(entries: &str) -> String {
    format!(
        "{}{}",
        tts("", &format!("\n[chains.speak.languages]\n{entries}")),
        other("tts", "")
    )
}

#[test]
fn a_value_is_checked_whatever_its_key_gave() {
    assert_eq!(
        found(&with_languages("\"hi_IN\" = \"nochain\"\n")),
        [
            (ConfigErrorKind::InvalidLanguage, 10, 1),
            (ConfigErrorKind::UnknownChain, 10, 11),
        ]
    );
    assert_eq!(
        found(&with_languages("hi = \"other\"\nHI = \"nochain\"\n")),
        [
            (ConfigErrorKind::Duplicate, 11, 1),
            (ConfigErrorKind::UnknownChain, 11, 6),
        ]
    );
}

#[test]
fn default_is_not_a_language_of_a_chain_in_any_case() {
    for key in ["default", "Default", "DEFAULT"] {
        let error = single(
            &with_languages(&format!("{key} = \"other\"\n")),
            ConfigErrorKind::InvalidLanguage,
            10,
        );
        assert!(error.message.contains("itself"), "{error}");
        assert!(error.message.contains("every other language"), "{error}");
    }
    assert_eq!(
        found(&with_languages("default = \"nochain\"\n")),
        [
            (ConfigErrorKind::InvalidLanguage, 10, 1),
            (ConfigErrorKind::UnknownChain, 10, 11),
        ]
    );
}
