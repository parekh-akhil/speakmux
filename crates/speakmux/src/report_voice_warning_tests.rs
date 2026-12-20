//! The warnings of voices and languages in the report: a default voice
//! that is an alias without a voice for a target, and chains or default
//! languages that no model of their chain speaks.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::tests::{report_of, set};
use super::voices_tests::{ARABIC, ENGLISH, speaking, warnings};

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
