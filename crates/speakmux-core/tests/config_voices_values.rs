//! `[voices.aliases.<name>]`: the voices that are refused, the keys the
//! section does not know, and where each error is found.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use config_common::{errors, single};
use speakmux_core::config::{ConfigErrorKind, MAX_VOICE_LENGTH};

/// Two provider entries, lines 1 to 6. A table that follows starts on line 7.
const PROVIDERS: &str = "[providers.groq]\ncredentials = [\"env:GROQ_KEY\"]\n\n\
                         [providers.my_server]\ncredentials = [\"env:SERVER_KEY\"]\n\n";

#[test]
fn a_voice_that_breaks_the_rule_is_refused_without_being_repeated() {
    let too_long = "v".repeat(MAX_VOICE_LENGTH + 1);
    for voice in [
        "",
        "   ",
        "\\t",
        "\\n",
        "bad\\u0007voice",
        "zero\\u200Bwidth",
        "\\u202Eevil",
        "\\ufeffbom",
        &too_long,
    ] {
        let plain = format!("{PROVIDERS}[voices.aliases.a]\ngroq = \"{voice}\"\n");
        let error = single(&plain, ConfigErrorKind::InvalidVoice, 8);
        assert!(!error.message.contains("bad"), "{error}");
        assert!(!error.message.contains(&too_long), "{error}");

        let table = format!("{PROVIDERS}[voices.aliases.a]\ngroq = {{ default = \"{voice}\" }}\n");
        single(&table, ConfigErrorKind::InvalidVoice, 8);

        let language = format!(
            "{PROVIDERS}[voices.aliases.a]\ngroq = {{ default = \"d\", hi = \"{voice}\" }}\n"
        );
        single(&language, ConfigErrorKind::InvalidVoice, 8);
    }
}

#[test]
fn a_voice_that_is_not_text_is_refused() {
    for value in ["5", "true", "[\"a\"]", "{ default = 5 }"] {
        single(
            &format!("{PROVIDERS}[voices.aliases.a]\ngroq = {value}\n"),
            ConfigErrorKind::WrongType,
            8,
        );
    }
    single(
        &format!("{PROVIDERS}[voices.aliases]\na = \"v\"\n"),
        ConfigErrorKind::WrongType,
        8,
    );
}

#[test]
fn the_message_for_a_wrong_voice_value_does_not_repeat_it() {
    let text = format!("{PROVIDERS}[voices.aliases.a]\ngroq = 123456789012\n");

    let error = single(&text, ConfigErrorKind::WrongType, 8);

    assert!(!error.message.contains("123456789012"), "{error}");
}

#[test]
fn unknown_keys_of_the_section_are_refused() {
    single("[voices]\nenable = false\n", ConfigErrorKind::UnknownKey, 2);
    single(
        "[voices.alias.a]\ngroq = \"v\"\n",
        ConfigErrorKind::UnknownKey,
        1,
    );
}

#[test]
fn every_problem_of_several_aliases_is_found_in_one_pass() {
    let text = format!(
        "{PROVIDERS}[voices.aliases.a]\nnope = \"v\"\nmy_server = \"\"\n\n\
         [voices.aliases.b]\n"
    );

    let found = errors(&text);

    let kinds: Vec<_> = found.iter().map(|error| error.kind).collect();
    assert_eq!(
        kinds,
        [
            ConfigErrorKind::UnknownProvider,
            ConfigErrorKind::InvalidVoice,
            ConfigErrorKind::NoVoices
        ]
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

/// The column, counted from 1, of the first `needle` in `line`.
fn column(line: &str, needle: &str) -> usize {
    line.find(needle).unwrap() + 1
}

#[test]
fn a_value_is_checked_whatever_its_key_gave() {
    let line = "groq = { default = \"d\", \"hi_IN\" = \"\" }";
    let text = format!("{PROVIDERS}[voices.aliases.a]\n{line}\n");

    assert_eq!(
        found(&text),
        [
            (
                ConfigErrorKind::InvalidLanguage,
                8,
                column(line, "\"hi_IN\"")
            ),
            (ConfigErrorKind::InvalidVoice, 8, column(line, "\"\" }")),
        ]
    );

    let line = "groq = { default = \"d\", hi = \"a\", HI = \"\" }";
    let text = format!("{PROVIDERS}[voices.aliases.a]\n{line}\n");
    assert_eq!(
        found(&text),
        [
            (ConfigErrorKind::Duplicate, 8, column(line, "HI")),
            (ConfigErrorKind::InvalidVoice, 8, column(line, "\"\" }")),
        ]
    );
}

#[test]
fn default_in_another_case_gives_the_one_finding_that_fits() {
    let line = "groq = { Default = \"e\" }";
    let text = format!("{PROVIDERS}[voices.aliases.a]\n{line}\n");

    let error = single(&text, ConfigErrorKind::MissingKey, 8);

    assert!(error.message.contains("case"), "{error}");
    assert!(error.message.contains("`default`"), "{error}");
    assert_eq!(error.position.unwrap().column, column(line, "{"));
}

#[test]
fn the_voice_of_default_in_another_case_is_checked_too() {
    let line = "groq = { Default = \"\" }";
    let text = format!("{PROVIDERS}[voices.aliases.a]\n{line}\n");
    assert_eq!(
        found(&text),
        [
            (ConfigErrorKind::MissingKey, 8, column(line, "{")),
            (ConfigErrorKind::InvalidVoice, 8, column(line, "\"\" }")),
        ]
    );

    let line = "groq = { default = \"d\", Default = \"\" }";
    let text = format!("{PROVIDERS}[voices.aliases.a]\n{line}\n");
    assert_eq!(
        found(&text),
        [
            (ConfigErrorKind::Duplicate, 8, column(line, "Default")),
            (ConfigErrorKind::InvalidVoice, 8, column(line, "\"\" }")),
        ]
    );
}

#[test]
fn a_date_is_not_a_voice_and_the_message_says_what_is() {
    let error = single(
        &format!("{PROVIDERS}[voices.aliases.a]\ngroq = 1979-05-27\n"),
        ConfigErrorKind::WrongType,
        8,
    );

    assert!(!error.message.contains("spanned"), "{error}");
    assert!(error.message.contains("voice"), "{error}");
}

#[test]
fn a_bare_key_that_is_not_shown_does_not_talk_of_a_target() {
    let error = single(
        &format!("{PROVIDERS}[voices.aliases.a]\n\"SK-Secret0123456789ABCDEF\" = \"v\"\n"),
        ConfigErrorKind::UnknownProvider,
        8,
    );

    assert!(!error.message.contains("target"), "{error}");
    assert!(error.message.contains("not shown"), "{error}");
}
