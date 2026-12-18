//! Voices and languages in the report: the settings with their origin, the
//! aliases, the settings of each chain, and the warnings of likely mistakes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::{HIDDEN_NAME, HIDDEN_VOICE};

use super::tests::{block, report_of, set};

const VOICES: &str = include_str!("../tests/fixtures/check_config/voices.toml");
const GOLDEN: &str = include_str!("../tests/fixtures/check_config/voices.report.txt");

pub(super) const ENGLISH: &str = "groq/canopylabs/orpheus-v1-english";
pub(super) const ARABIC: &str = "groq/canopylabs/orpheus-arabic-saudi";

/// A key a voice or a name must never be printed as.
const SECRET: &str = "sk-zq-voice-marker-0123456789";

/// One Groq entry and the chain `speak`, of kind `tts`, with the targets
/// `targets` in one step, then `more`.
pub(super) fn speaking(targets: &[&str], chain: &str, more: &str) -> String {
    format!(
        "[providers.groq]\ncredentials = [\"env:KEY_A\"]\n\n[chains.speak]\nkind = \"tts\"\n\
         deadline_ms = 1000\n{chain}\n[[chains.speak.steps]]\ntargets = {targets:?}\n\n{more}"
    )
}

/// The lines of `report` that are warnings.
pub(super) fn warnings(report: &str) -> Vec<&str> {
    report
        .lines()
        .filter(|line| line.starts_with("Warning: "))
        .collect()
}

#[test]
fn the_report_of_the_voices_fixture_is_the_golden_file() {
    let report = report_of(VOICES, &set(&["SPEAKMUX_CHECK_FIXTURE_KEY_1"]));

    assert_eq!(report, GOLDEN.replace("\r\n", "\n"));
}

#[test]
fn the_default_settings_have_no_mark_and_no_alias() {
    let report = report_of(&speaking(&[ENGLISH], "", ""), &set(&[]));

    assert_eq!(
        block(&report, "[voices]"),
        [
            "[voices]",
            "enabled = true",
            "aliases (0)",
            "[language]",
            "detect = true",
            "enforce = true",
            "min_share_percent = 20",
            "scripts (2):",
            "devanagari = \"hi\"",
            "gujarati = \"gu\"",
        ]
    );
}

/// An alias of a switched-off section is printed, with the switch marked.
/// It is not checked for its voices; a `default_voice` that names it is
/// warned of, because that name then goes to the providers as a voice.
#[test]
fn aliases_that_are_switched_off_are_printed_and_not_checked() {
    let aliases =
        format!("[voices]\nenabled = false\n\n[voices.aliases.news]\n\"{ENGLISH}\" = \"hannah\"\n");
    let text = speaking(&[ARABIC], "default_voice = \"news\"\n", &aliases);

    let report = report_of(&text, &set(&[]));

    assert_eq!(
        block(&report, "[voices]"),
        [
            "[voices]",
            "enabled = false  (default true)",
            "aliases (1):  (disabled: no alias is used)",
            "news",
            &format!("{ENGLISH}: default = \"hannah\""),
            "[language]",
            "detect = true",
            "enforce = true",
            "min_share_percent = 20",
            "scripts (2):",
            "devanagari = \"hi\"",
            "gujarati = \"gu\"",
        ]
    );
    assert_eq!(
        warnings(&report),
        [
            "Warning: chain `speak`: its `default_voice` is the voice alias `news`, but `[voices]` \
             is off: a request with no `voice` sends that name to the providers as a voice."
        ]
    );
}

/// Alias names and voices follow the rule for text that may be a secret:
/// the ordinary ones are printed, with a space in a voice too, and the
/// others are not. The name of a chain is printed as written wherever it
/// stands, a long one too: the report must name its chains.
#[test]
fn a_voice_or_an_alias_name_that_may_be_a_secret_is_not_printed() {
    let long = "a".repeat(40);
    let aliases = format!(
        "[voices.aliases.{long}]\ngroq = \"{SECRET}\"\n\n[voices.aliases.fine]\n\
         groq = {{ default = \"Jenny Neural\", ar = \"{SECRET}\", hi = \"hi-IN-SwaraNeural\" }}\n\
         \"{ARABIC}\" = \"en-US-AvaNeural\"\n\n[voices.aliases.second]\ngroq = \"troy\"\n\n\
         [chains.{long}]\nkind = \"tts\"\ndeadline_ms = 1000\n\n\
         [[chains.{long}.steps]]\ntargets = [\"{ARABIC}\"]\n"
    );
    let chain = format!(
        "default_voice = \"{SECRET}\"\ndefault_language = \"en-GB\"\n\
         [chains.speak.languages]\nar = \"{long}\"\n"
    );
    let text = speaking(&[ENGLISH], &chain, &aliases);

    let report = report_of(&text, &set(&[]));

    assert!(!report.contains(SECRET), "{report}");
    assert_eq!(
        block(&report, "aliases (3):"),
        [
            "aliases (3):",
            HIDDEN_NAME,
            &format!("groq: default = {HIDDEN_VOICE}"),
            "fine",
            &format!(
                "groq: default = \"Jenny Neural\", ar = {HIDDEN_VOICE}, hi = \"hi-IN-SwaraNeural\""
            ),
            &format!("{ARABIC}: default = \"en-US-AvaNeural\""),
            "second",
            "groq: default = \"troy\"",
            "[language]",
            "detect = true",
            "enforce = true",
            "min_share_percent = 20",
            "scripts (2):",
            "devanagari = \"hi\"",
            "gujarati = \"gu\"",
        ]
    );
    assert_eq!(
        block(&report, "speak")[..7],
        [
            "speak",
            "kind = \"tts\"",
            "deadline_ms = 1000",
            &format!("default_voice = {HIDDEN_VOICE}"),
            "default_language = \"en-GB\"",
            "languages (1):",
            &format!("ar = \"{long}\""),
        ]
    );
    assert_eq!(
        block(&report, &long)[..3],
        [long.as_str(), "kind = \"tts\"", "deadline_ms = 1000"]
    );
    assert_eq!(warnings(&report), Vec::<&str>::new());
}

/// A chain without `default_voice` or `default_language` or `languages`
/// prints none of them.
#[test]
fn a_chain_prints_only_the_voice_and_language_settings_it_has() {
    let report = report_of(&speaking(&[ENGLISH], "", ""), &set(&[]));

    assert!(!report.contains("default_voice"));
    assert!(!report.contains("default_language"));
    assert!(!report.contains("languages ("));
}

/// A `default_voice` that is an alias is printed by the rule for the name of
/// an alias, as under `[voices]`: a long name made of short words would pass
/// as a voice, and is hidden in both places.
#[test]
fn a_default_voice_that_is_an_alias_is_shown_as_its_name_is() {
    let long = "narrator-of-the-long-evening-news-x";
    let aliases = format!("[voices.aliases.{long}]\n\"{ENGLISH}\" = \"troy\"\n");
    let text = speaking(
        &[ENGLISH],
        &format!("default_voice = \"{long}\"\n"),
        &aliases,
    );

    let report = report_of(&text, &set(&[]));

    assert_eq!(
        block(&report, "[voices]")[2..4],
        ["aliases (1):", HIDDEN_NAME]
    );
    let chain = block(&report, "speak");
    assert!(
        chain.contains(&format!("default_voice = {HIDDEN_NAME}").as_str()),
        "{chain:?}"
    );
    assert!(!report.contains(long), "{report}");
}
