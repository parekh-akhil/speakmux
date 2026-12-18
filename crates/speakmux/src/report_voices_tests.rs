//! Voices and languages in the report: the settings with their origin, the
//! aliases, the settings of each chain, and the warnings of likely mistakes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::{HIDDEN_NAME, HIDDEN_VOICE};

use super::tests::{block, report_of, set};

const VOICES: &str = include_str!("../tests/fixtures/check_config/voices.toml");
const GOLDEN: &str = include_str!("../tests/fixtures/check_config/voices.report.txt");

const ENGLISH: &str = "groq/canopylabs/orpheus-v1-english";
const ARABIC: &str = "groq/canopylabs/orpheus-arabic-saudi";

/// A key a voice or a name must never be printed as.
const SECRET: &str = "sk-zq-voice-marker-0123456789";

/// One Groq entry and the chain `speak`, of kind `tts`, with the targets
/// `targets` in one step, then `more`.
fn speaking(targets: &[&str], chain: &str, more: &str) -> String {
    format!(
        "[providers.groq]\ncredentials = [\"env:KEY_A\"]\n\n[chains.speak]\nkind = \"tts\"\n\
         deadline_ms = 1000\n{chain}\n[[chains.speak.steps]]\ntargets = {targets:?}\n\n{more}"
    )
}

fn warnings(report: &str) -> Vec<&str> {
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

/// An alias of a switched-off section is printed, with the switch marked,
/// and warns of nothing.
#[test]
fn aliases_that_are_switched_off_are_printed_and_give_no_warning() {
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
    assert_eq!(warnings(&report), Vec::<&str>::new());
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

#[test]
fn a_default_voice_that_is_an_alias_without_a_voice_for_a_target_is_a_warning() {
    let aliases = format!("[voices.aliases.news]\n\"{ENGLISH}\" = \"hannah\"\n");
    let text = speaking(&[ENGLISH, ARABIC], "default_voice = \"news\"\n", &aliases);

    let report = report_of(&text, &set(&[]));
    let found = warnings(&report);

    assert_eq!(
        found,
        [format!(
            "Warning: chain `speak`: its `default_voice` is the voice alias `news`, which has no \
             voice for the target `{ARABIC}`: a request with no `voice` is refused for that \
             target, and the chain moves on."
        )]
    );
}

/// A target that two steps of a chain hold is warned of once.
#[test]
fn a_target_in_two_steps_is_one_warning() {
    let more = format!(
        "[[chains.speak.steps]]\ntargets = [\"{ARABIC}\"]\n\n\
         [voices.aliases.news]\n\"{ENGLISH}\" = \"hannah\"\n"
    );
    let text = speaking(&[ENGLISH, ARABIC], "default_voice = \"news\"\n", &more);

    let report = report_of(&text, &set(&[]));

    let steps = report
        .lines()
        .filter(|line| line.trim().starts_with("step "));
    assert_eq!(steps.count(), 2, "{report}");
    assert_eq!(
        warnings(&report),
        [format!(
            "Warning: chain `speak`: its `default_voice` is the voice alias `news`, which has no \
             voice for the target `{ARABIC}`: a request with no `voice` is refused for that \
             target, and the chain moves on."
        )]
    );
}

/// A voice for the provider entry covers every model of it; one that is not an
/// alias is the provider's own voice; neither is a mistake.
#[test]
fn a_default_voice_every_target_has_a_voice_for_is_no_warning() {
    let aliases = "[voices.aliases.news]\ngroq = \"hannah\"\n";
    let alias = speaking(&[ENGLISH, ARABIC], "default_voice = \"news\"\n", aliases);
    let plain = speaking(&[ENGLISH, ARABIC], "default_voice = \"hannah\"\n", "");

    assert_eq!(warnings(&report_of(&alias, &set(&[]))), Vec::<&str>::new());
    assert_eq!(warnings(&report_of(&plain, &set(&[]))), Vec::<&str>::new());
}

/// With `default_voice` of the first chain used by a chain of `languages`
/// that has none, the targets of that chain count too. A chain of its own
/// default voice is judged by that one.
#[test]
fn the_targets_of_a_chain_of_languages_without_a_default_voice_are_checked() {
    let aliases = format!(
        "[voices.aliases.news]\n\"{ENGLISH}\" = \"hannah\"\n\n\
                           [voices.aliases.other]\ngroq = \"hannah\"\n"
    );
    let chains = format!(
        "[chains.speak.languages]\nar = \"arabic\"\nar-SA = \"gulf\"\n\n\
         [chains.arabic]\nkind = \"tts\"\ndeadline_ms = 1000\n\n[[chains.arabic.steps]]\n\
         targets = [\"{ARABIC}\"]\n\n[chains.gulf]\nkind = \"tts\"\ndeadline_ms = 1000\n\
         default_voice = \"other\"\n\n[[chains.gulf.steps]]\ntargets = [\"{ARABIC}\"]\n"
    );
    let text = speaking(
        &[ENGLISH],
        "default_voice = \"news\"\n",
        &format!("{aliases}{chains}"),
    );

    let report = report_of(&text, &set(&[]));
    let found = warnings(&report);

    assert_eq!(
        found,
        [format!(
            "Warning: chain `speak`: its `default_voice` is the voice alias `news`, which has no \
             voice for the target `{ARABIC}` of the chain `arabic`: a request with no `voice` is \
             refused for that target, and the chain moves on."
        )]
    );
}

/// The chain for a language that no model of it speaks refuses everything
/// in it. A model whose manifest lists no languages is not checked, and a
/// target with such a model keeps the chain free of the warning.
#[test]
fn a_chain_of_languages_that_speaks_none_of_the_language_is_a_warning() {
    let named = |code: &str, target: &str| {
        let chain = format!("[chains.speak.languages]\n{code} = \"other\"\n");
        let other = format!(
            "[chains.other]\nkind = \"tts\"\ndeadline_ms = 1000\n\n[[chains.other.steps]]\n\
             targets = [\"{target}\"]\n"
        );
        report_of(&speaking(&[ENGLISH], &chain, &other), &set(&[]))
    };

    let wrong = named("hi", ENGLISH);
    let with_region = named("ar-SA", ARABIC);
    let first_part = named("en-GB", ENGLISH);
    let unknown_model = named("hi", "groq/a-model-that-is-not-listed");

    assert_eq!(
        warnings(&wrong),
        [
            "Warning: chain `speak`: `languages` names the chain `other` for `hi`, but no model of \
             that chain lists a language that fits `hi`: it would refuse every request in that \
             language."
        ]
    );
    assert_eq!(warnings(&with_region), Vec::<&str>::new());
    assert_eq!(warnings(&first_part), Vec::<&str>::new());
    assert!(
        warnings(&unknown_model)
            .iter()
            .all(|line| line.contains("does not list")),
        "only the unlisted model is a warning"
    );
}

#[test]
fn a_speech_to_text_chain_of_models_without_languages_gives_no_warning() {
    let text = "[providers.groq]\ncredentials = [\"env:KEY_A\"]\n\n[chains.listen]\nkind = \"stt\"\n\
                deadline_ms = 1000\n\n[chains.listen.languages]\nhi = \"hindi\"\n\n\
                [[chains.listen.steps]]\ntargets = [\"groq/whisper-large-v3\"]\n\n\
                [chains.hindi]\nkind = \"stt\"\ndeadline_ms = 1000\n\n\
                [[chains.hindi.steps]]\ntargets = [\"groq/whisper-large-v3-turbo\"]\n";

    let report = report_of(text, &set(&[]));

    assert_eq!(warnings(&report), Vec::<&str>::new());
    assert!(report.contains("languages (1):"));
}

#[test]
fn a_default_language_no_model_of_the_chain_speaks_is_a_warning() {
    let wrong = speaking(&[ENGLISH], "default_language = \"ar\"\n", "");
    let right = speaking(&[ENGLISH], "default_language = \"en-US\"\n", "");
    let routed = format!(
        "[chains.speak.languages]\nar = \"arabic\"\n\n[chains.arabic]\nkind = \"tts\"\n\
         deadline_ms = 1000\n\n[[chains.arabic.steps]]\ntargets = [\"{ARABIC}\"]\n"
    );
    let named = speaking(&[ENGLISH], "default_language = \"ar\"\n", &routed);

    let report = report_of(&wrong, &set(&[]));

    assert_eq!(
        warnings(&report),
        [
            "Warning: chain `speak`: its `default_language` is `ar` and its `languages` name no \
             chain for it, but no model of the chain lists a language that fits `ar`: it would \
             refuse every request that has no language of its own."
        ]
    );
    assert_eq!(warnings(&report_of(&right, &set(&[]))), Vec::<&str>::new());
    assert_eq!(warnings(&report_of(&named, &set(&[]))), Vec::<&str>::new());
}

/// Neither the language of a chain nor of a default is a mistake while
/// `enforce` is off: no target refuses a language then.
#[test]
fn no_language_warning_while_enforce_is_off() {
    let chain = "default_language = \"ar\"\n[chains.speak.languages]\nhi = \"other\"\n";
    let other = format!(
        "[language]\nenforce = false\n\n[chains.other]\nkind = \"tts\"\ndeadline_ms = 1000\n\n\
         [[chains.other.steps]]\ntargets = [\"{ENGLISH}\"]\n"
    );
    let text = speaking(&[ENGLISH], chain, &other);

    let report = report_of(&text, &set(&[]));

    assert_eq!(warnings(&report), Vec::<&str>::new());
    assert!(report.contains("enforce = false  (default true)"));
}

/// A chain with a default voice and a chain of its `languages` without one,
/// or the other way round, is allowed.
#[test]
fn a_default_voice_on_one_of_two_chains_is_no_warning() {
    let aliases = "[voices.aliases.news]\ngroq = \"hannah\"\n";
    let other = |voice: &str| {
        format!(
            "[chains.other]\nkind = \"tts\"\ndeadline_ms = 1000\n{voice}\n[[chains.other.steps]]\n\
             targets = [\"{ARABIC}\"]\n"
        )
    };
    let languages = "[chains.speak.languages]\nar = \"other\"\n";
    let first = speaking(
        &[ENGLISH],
        "default_voice = \"news\"\n",
        &format!("{aliases}{languages}\n{}", other("")),
    );
    let second = speaking(
        &[ENGLISH],
        "",
        &format!(
            "{aliases}{languages}\n{}",
            other("default_voice = \"news\"\n")
        ),
    );

    assert_eq!(warnings(&report_of(&first, &set(&[]))), Vec::<&str>::new());
    assert_eq!(warnings(&report_of(&second, &set(&[]))), Vec::<&str>::new());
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
