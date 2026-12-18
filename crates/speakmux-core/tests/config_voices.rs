//! `[voices]` and `[voices.aliases.<name>]`: what loads, and what must not.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use config_common::{errors, single};
use speakmux_core::config::{
    AliasTarget, Config, ConfigErrorKind, MAX_VOICE_LENGTH, TargetRef, VoicesConfig, load,
};

/// Two provider entries, lines 1 to 6. A table that follows starts on line 7.
const PROVIDERS: &str = "[providers.groq]\ncredentials = [\"env:GROQ_KEY\"]\n\n\
                         [providers.my_server]\ncredentials = [\"env:SERVER_KEY\"]\n\n";

fn loaded(tables: &str) -> Config {
    load(&format!("{PROVIDERS}{tables}"), "config.toml").unwrap()
}

fn target(text: &str) -> TargetRef {
    TargetRef::parse(text).unwrap()
}

#[test]
fn without_the_section_aliases_are_on_and_there_are_none() {
    let config = load("", "config.toml").unwrap();

    assert_eq!(config.voices, VoicesConfig::default());
    assert!(config.voices.enabled);
    assert!(config.voices.aliases.is_empty());
    assert_eq!(
        config.voices.fields(),
        [("enabled", "true".to_owned())],
        "the fields the page and the report show"
    );
}

#[test]
fn the_switch_is_read() {
    let config = loaded("[voices]\nenabled = false\n");

    assert!(!config.voices.enabled);
    assert_eq!(config.voices.fields(), [("enabled", "false".to_owned())]);
}

#[test]
fn the_aliases_of_the_decision_record_load() {
    let config = loaded(
        "[voices]\nenabled = true\n\n[voices.aliases.narrator]\n\
         \"groq/canopylabs/orpheus-v1-english\" = \"troy\"\n\
         \"groq/canopylabs/orpheus-arabic-saudi\" = \"abdullah\"\n\
         \"my_server\" = { default = \"anna\", hi = \"asha\" }\n",
    );

    let narrator = &config.voices.aliases["narrator"];
    let english = narrator
        .voices_for(&target("groq/canopylabs/orpheus-v1-english"))
        .unwrap();
    assert_eq!(english.voice(None), "troy");
    assert_eq!(english.voice(Some("hi")), "troy");
    let arabic = narrator
        .voices_for(&target("groq/canopylabs/orpheus-arabic-saudi"))
        .unwrap();
    assert_eq!(arabic.voice(None), "abdullah");
    assert!(narrator.voices_for(&target("groq/whisper")).is_none());
    assert!(narrator.voices_for(&target("other/m")).is_none());

    let mine = narrator.voices_for(&target("my_server/any-model")).unwrap();
    assert_eq!(mine.default, "anna");
    assert_eq!(mine.voice(None), "anna");
    assert_eq!(mine.voice(Some("hi")), "asha");
    assert_eq!(mine.voice(Some("fr")), "anna");

    let of_model = narrator.voices_of_model(&target("groq/canopylabs/orpheus-v1-english"));
    assert_eq!(of_model.unwrap().default, "troy");
    assert!(
        narrator
            .voices_of_model(&target("my_server/any-model"))
            .is_none(),
        "the key of an entry names no model"
    );
}

#[test]
fn the_voice_of_a_language_is_found_by_the_whole_code_then_the_first_part() {
    let config = loaded(
        "[voices.aliases.a]\n\"my_server\" = { default = \"d\", hi = \"h\", \"hi-IN\" = \"hin\", \
         PT = \"p\" }\n",
    );

    let voices = config.voices.aliases["a"]
        .voices_for(&target("my_server/m"))
        .unwrap();

    assert_eq!(voices.voice(Some("hi-IN")), "hin");
    assert_eq!(voices.voice(Some("HI-in")), "hin", "case is not compared");
    assert_eq!(voices.voice(Some("hi-PK")), "h");
    assert_eq!(voices.voice(Some("hi")), "h");
    assert_eq!(voices.voice(Some("pt-BR")), "p");
    assert_eq!(voices.voice(Some("pt")), "p");
    assert_eq!(voices.voice(Some("fr-CA")), "d");
    assert_eq!(voices.voice(None), "d");
    let written: Vec<&str> = voices.languages.iter().map(|(code, _)| code).collect();
    assert_eq!(written, ["hi", "hi-IN", "PT"], "codes keep their case");
}

#[test]
fn a_model_of_a_provider_is_more_specific_than_the_provider() {
    let config = loaded("[voices.aliases.a]\n\"groq\" = \"entry\"\n\"groq/m1\" = \"model\"\n");
    let alias = &config.voices.aliases["a"];

    assert_eq!(
        alias.voices_for(&target("groq/m1")).unwrap().voice(None),
        "model"
    );
    assert_eq!(
        alias.voices_for(&target("groq/m2")).unwrap().voice(None),
        "entry"
    );
    assert_eq!(
        alias
            .targets
            .iter()
            .map(|(at, _)| at.clone())
            .collect::<Vec<_>>(),
        [
            AliasTarget {
                provider: "groq".to_owned(),
                model: None
            },
            AliasTarget {
                provider: "groq".to_owned(),
                model: Some("m1".to_owned())
            },
        ]
    );
}

#[test]
fn a_name_of_an_alias_may_be_a_real_voice_and_a_voice_may_hold_spaces() {
    let longest = "x".repeat(MAX_VOICE_LENGTH);
    let config = loaded(&format!(
        "[voices.aliases.alloy]\ngroq = \"Anna Maria\"\nmy_server = \"{longest}\"\n"
    ));

    let alloy = &config.voices.aliases["alloy"];
    assert_eq!(
        alloy.voices_for(&target("groq/m")).unwrap().voice(None),
        "Anna Maria"
    );
    assert_eq!(
        alloy
            .voices_for(&target("my_server/m"))
            .unwrap()
            .voice(None),
        longest
    );
}

/// The repository checks the parts that are off as it checks the ones that
/// are on: a bad `max_pieces` is refused while `[chunking]` is off, a key
/// that is not a reference while `[server.auth]` is off.
#[test]
fn aliases_are_checked_while_the_switch_is_off() {
    let text =
        format!("{PROVIDERS}[voices]\nenabled = false\n\n[voices.aliases.a]\n\"nope\" = \"v\"\n");

    let error = single(&text, ConfigErrorKind::UnknownProvider, 11);

    assert!(error.message.contains("nope"), "{error}");
}

#[test]
fn aliases_that_are_off_are_still_in_the_configuration() {
    let config = loaded("[voices]\nenabled = false\n\n[voices.aliases.a]\ngroq = \"v\"\n");

    assert!(!config.voices.enabled);
    assert!(config.voices.aliases.contains_key("a"));
}

#[test]
fn a_key_that_names_no_provider_is_refused_and_not_repeated_when_it_may_be_a_secret() {
    let error = single(
        &format!("{PROVIDERS}[voices.aliases.a]\n\"nope/some-model\" = \"v\"\n"),
        ConfigErrorKind::UnknownProvider,
        8,
    );
    assert!(error.message.contains("`nope`"), "{error}");
    assert!(
        error.message.contains("groq"),
        "the configured ones: {error}"
    );

    let secret = "SK-Secret0123456789ABCDEF";
    for key in [secret.to_owned(), format!("{secret}/model")] {
        let error = single(
            &format!("{PROVIDERS}[voices.aliases.a]\n\"{key}\" = \"v\"\n"),
            ConfigErrorKind::UnknownProvider,
            8,
        );
        assert!(!error.message.contains(secret), "{error}");
    }
}

#[test]
fn a_key_that_is_no_target_is_refused_without_being_repeated() {
    for key in [
        "groq/",
        "groq//m",
        "groq/m/",
        "groq/a b",
        "groq/\u{200b}m",
        "/m",
    ] {
        let error = single(
            &format!("{PROVIDERS}[voices.aliases.a]\n\"{key}\" = \"v\"\n"),
            ConfigErrorKind::InvalidTarget,
            8,
        );
        assert!(key.len() < 5 || !error.message.contains(key), "{error}");
        assert!(error.message.contains("provider/model"), "{error}");
    }
}

#[test]
fn an_alias_table_that_is_empty_is_refused() {
    let error = single(
        &format!("{PROVIDERS}[voices.aliases.empty]\n"),
        ConfigErrorKind::NoVoices,
        7,
    );

    assert!(error.message.contains("at least one"), "{error}");
}

#[test]
fn an_alias_name_follows_the_rule_for_names_of_entries() {
    for name in ["Alloy", "has space", "\"a.b\"", "\"\""] {
        let table = if name.starts_with('"') {
            format!("[voices.aliases.{name}]")
        } else {
            format!("[voices.aliases.\"{name}\"]")
        };
        let text = format!("{PROVIDERS}{table}\ngroq = \"v\"\n");
        single(&text, ConfigErrorKind::InvalidName, 7);
    }
    let longest = "a".repeat(64);
    loaded(&format!("[voices.aliases.{longest}]\ngroq = \"v\"\n"));
    let too_long = "a".repeat(65);
    single(
        &format!("{PROVIDERS}[voices.aliases.{too_long}]\ngroq = \"v\"\n"),
        ConfigErrorKind::InvalidName,
        7,
    );
}

#[test]
fn a_table_of_voices_needs_a_default() {
    let error = single(
        &format!("{PROVIDERS}[voices.aliases.a]\nmy_server = {{ hi = \"asha\" }}\n"),
        ConfigErrorKind::MissingKey,
        8,
    );
    assert!(error.message.contains("default"), "{error}");

    single(
        &format!("{PROVIDERS}[voices.aliases.a]\nmy_server = {{}}\n"),
        ConfigErrorKind::MissingKey,
        8,
    );
}

#[test]
fn a_language_code_of_the_wrong_form_is_refused_without_being_repeated() {
    for code in [
        "h",
        "hi_IN",
        "hi--IN",
        "-hi",
        "hi-",
        "toolongcode",
        "h1",
        "hi-toolongpart",
    ] {
        let text = format!(
            "{PROVIDERS}[voices.aliases.a]\nmy_server = {{ default = \"d\", \"{code}\" = \"v\" }}\n"
        );
        let error = single(&text, ConfigErrorKind::InvalidLanguage, 8);
        assert!(code.len() < 4 || !error.message.contains(code), "{error}");
        assert!(error.message.contains("35"), "{error}");
    }
}

#[test]
fn a_language_code_twice_in_another_case_is_refused() {
    let text = format!(
        "{PROVIDERS}[voices.aliases.a]\nmy_server = {{ default = \"d\", hi = \"a\", HI = \"b\" }}\n"
    );

    let error = single(&text, ConfigErrorKind::Duplicate, 8);

    assert!(error.message.contains("case"), "{error}");
    assert!(!error.message.contains("HI"), "{error}");
}

#[test]
fn the_key_default_is_the_default_and_not_a_language() {
    let config = loaded("[voices.aliases.a]\nmy_server = { default = \"d\" }\n");

    let voices = config.voices.aliases["a"]
        .voices_for(&target("my_server/m"))
        .unwrap();
    assert!(voices.languages.is_empty());
    assert_eq!(voices.voice(Some("default")), "d");
}

#[test]
fn the_key_default_in_another_case_is_the_same_key_twice() {
    let text = format!(
        "{PROVIDERS}[voices.aliases.a]\nmy_server = {{ default = \"d\", Default = \"e\" }}\n"
    );

    let error = single(&text, ConfigErrorKind::Duplicate, 8);

    assert!(error.message.contains("default"), "{error}");
}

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
