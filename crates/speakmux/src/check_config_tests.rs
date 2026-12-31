//! Checking the text of a configuration without a file or a process.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_providers::registry::{self, Sides};

use speakmux_core::config::load;

use super::{check, check_with, file_problems, printed};

const VALID: &str = include_str!("../tests/fixtures/check_config/valid.toml");
const WRONG_SIDE: &str = include_str!("../tests/fixtures/check_config/wrong_side.toml");

/// The sides of the registry, except that the kind `groq` serves speech to
/// text only. Every kind of the registry serves both sides, so a kind with
/// one side is given by hand here: no kind is added to the registry for a
/// test.
fn groq_listens_only(kind: &str) -> Option<Sides> {
    let only_stt = Sides {
        stt: true,
        tts: false,
    };
    registry::sides(kind).map(|sides| if kind == "groq" { only_stt } else { sides })
}

fn nothing_set() -> BTreeMap<String, String> {
    BTreeMap::new()
}

/// What the check refuses of `text`, which loads, apart from what serving
/// it needs: the problems the provider registry finds, as printed.
fn refused(text: &str, file: &str) -> Vec<String> {
    let config = load(text, file).unwrap();
    printed(file_problems(&config, text, &registry::sides), file)
}

fn set(names: &[&str]) -> BTreeMap<String, String> {
    names
        .iter()
        .map(|name| ((*name).to_owned(), "sk-check-secret-0123456789".to_owned()))
        .collect()
}

#[test]
fn a_valid_text_gives_the_report() {
    let gateway = set(&["SPEAKMUX_CHECK_FIXTURE_GATEWAY_KEY"]);

    let report = check(VALID, "any name.toml", &gateway).unwrap();

    assert!(report.starts_with("Providers (2)\n"), "{report}");
    assert!(
        !report.contains("any name.toml"),
        "the report names no file"
    );
}

/// Every example file shown in the guides passes the whole check, so a
/// guide cannot show a file that would be refused. An example that does not
/// write `[server…]` shows another part of a file, and is checked with
/// authentication turned off after it; one that does is checked as it is,
/// with the variables of its gateway keys set.
#[test]
fn every_configuration_shown_in_the_guides_is_valid() {
    let guides = [
        (
            "configuration.md",
            include_str!("../../../docs/configuration.md"),
        ),
        ("routing.md", include_str!("../../../docs/routing.md")),
        ("docker.md", include_str!("../../../docs/docker.md")),
        ("README.md", include_str!("../../../README.md")),
    ];
    for (guide, text) in guides {
        let text = text.replace("\r\n", "\n");
        let examples: Vec<&str> = text
            .split("```toml\n")
            .skip(1)
            .filter_map(|after| after.split("```").next())
            .collect();
        assert!(!examples.is_empty(), "{guide} shows configuration files");
        for example in examples {
            if example.contains("[server") {
                let checked = check(example, guide, &set(&["SPEAKMUX_GATEWAY_KEY"]));
                assert!(checked.is_ok(), "{guide}:\n{example}\n{checked:?}");
            } else {
                let problems = refused(example, guide);
                assert!(problems.is_empty(), "{guide}:\n{example}\n{problems:?}");
            }
        }
    }
}

#[test]
fn what_load_refuses_comes_first_and_alone() {
    // A value out of range and a kind no adapter has: the kind is checked
    // only once the file loads.
    let text = "[providers.mystery]\ncredentials = [\"env:A\"]\n\n[retry]\nmax_attempts = 0\n";

    let problems = check(text, "c.toml", &nothing_set()).unwrap_err();

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("c.toml:5:16: "), "{problems:?}");
}

#[test]
fn provider_problems_are_in_file_order_with_the_file_name_as_given() {
    let text = "[providers.zeta]\ncredentials = [\"env:A\"]\n\n[providers.groq]\n\
                base_url = \"https://example.test/v1\"\ncredentials = [\"env:B\"]\n\n\
                [providers.alpha]\nkind = \"openai_compatible\"\ncredentials = [\"env:C\"]\n";

    let file = r"dir\my config.toml";
    let problems = refused(text, file);

    assert_eq!(
        problems,
        [
            format!(
                "{file}:1:12: provider `zeta`: no adapter has the kind `zeta`; the known kinds \
                 are `deepgram`, `gemini`, `gnani`, `groq`, `local`, `openai`, `openai_compatible`, \
                 `sarvam`"
            ),
            format!(
                "{file}:4:12: provider `groq`: kind `groq` has a fixed address and takes no \
                 `base_url`"
            ),
            format!("{file}:8:12: provider `alpha`: kind `openai_compatible` needs a `base_url`"),
        ]
    );
}

#[test]
fn a_base_url_is_never_repeated_in_a_problem() {
    let text = "[providers.groq]\nbase_url = \"https://secret-host.example.test/v1\"\n\
                credentials = [\"env:B\"]\n";

    let problems = refused(text, "c.toml");

    assert_eq!(problems.len(), 1);
    assert!(!problems[0].contains("secret-host"), "{problems:?}");
}

#[test]
fn a_target_whose_provider_cannot_serve_the_kind_of_its_chain_is_refused_where_it_is_written() {
    let problems =
        check_with(WRONG_SIDE, "c.toml", &nothing_set(), &groq_listens_only).unwrap_err();

    // The two targets of the text-to-speech chain that name the entry, in
    // file order; not the target of the speech-to-text chain, and not the
    // target of an entry that serves both sides.
    assert_eq!(
        problems,
        [
            "c.toml:20:29: chain `speak` is of kind `tts` and cannot use its target \
             `listener/voice-b`: provider `listener` is of kind `groq`, which has no `tts` side",
            "c.toml:23:12: chain `speak` is of kind `tts` and cannot use its target \
             `listener/voice-c`: provider `listener` is of kind `groq`, which has no `tts` side",
        ]
    );
}

#[test]
fn a_speech_to_text_chain_is_refused_a_provider_that_only_speaks() {
    let only_tts = |kind: &str| {
        registry::sides(kind).map(|_| Sides {
            stt: false,
            tts: true,
        })
    };

    let problems = check_with(WRONG_SIDE, "c.toml", &nothing_set(), &only_tts).unwrap_err();

    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].starts_with("c.toml:30:12: chain `listen` is of kind `stt`"));
    assert!(problems[1].starts_with("c.toml:30:32: chain `listen` is of kind `stt`"));
    assert!(
        problems[1].ends_with("which has no `stt` side"),
        "{problems:?}"
    );
}

/// With the sides the registry declares, the same file is valid.
#[test]
fn the_registry_lets_a_chain_of_either_kind_name_any_kind_it_has() {
    let report = check(WRONG_SIDE, "c.toml", &nothing_set()).unwrap();

    assert!(report.contains("Chains (2)"), "{report}");
}

#[test]
fn a_chain_is_checked_only_for_a_provider_whose_kind_is_known() {
    // The kind of `mystery` is unknown: that is the one problem, at the
    // entry. Its target says nothing more.
    let text = "[providers.mystery]\ncredentials = [\"env:A\"]\n\n[providers.groq]\n\
                credentials = [\"env:B\"]\n\n[chains.c]\nkind = \"tts\"\ndeadline_ms = 1000\n\n\
                [[chains.c.steps]]\ntargets = [\"mystery/m\", \"groq/v\"]\n";

    let config = load(text, "c.toml").unwrap();
    let problems = printed(file_problems(&config, text, &groq_listens_only), "c.toml");

    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].starts_with("c.toml:1:12: provider `mystery`: no adapter has the kind"));
    assert!(problems[1].starts_with("c.toml:12:25: chain `c` is of kind `tts`"));
}

/// An unset variable is not a problem of the file, whether a gateway key or
/// a credential refers to it: the check may run on another machine than the
/// gateway. The report says it is not set, and that `serve` would refuse to
/// start.
#[test]
fn a_gateway_key_or_credential_that_is_not_set_is_reported_and_is_not_a_problem() {
    let text = "[providers.groq]\ncredentials = [\"env:CRED_A\"]\n\n[server.auth]\n\
                keys = [\"env:GATE_A\", \"env:GATE_B\", \"env:GATE_C\"]\n";

    let report = check(text, "c.toml", &set(&["GATE_B"])).unwrap();

    for name in ["GATE_A", "GATE_C", "CRED_A"] {
        assert!(
            report.contains(&format!("env:{name} is not set")),
            "{report}"
        );
    }
    assert!(report.ends_with(
        "Environment variables not set (3 of 4): CRED_A, GATE_A, GATE_C\n`serve` will refuse to \
         start while the variables of 3 gateway keys and credentials are not set.\n"
    ));
    assert!(!report.contains("sk-check-secret"));
    let all = check(
        text,
        "c.toml",
        &set(&["GATE_A", "GATE_B", "GATE_C", "CRED_A"]),
    )
    .unwrap();
    assert!(!all.contains("refuse"), "{all}");
}

/// Keys that are not used need no variable.
#[test]
fn a_gateway_key_is_not_needed_while_authentication_is_off() {
    let text = "[server.auth]\nenabled = false\nkeys = [\"env:GATE_A\"]\n";

    let report = check(text, "c.toml", &nothing_set()).unwrap();

    assert!(report.contains("env:GATE_A is not set"), "{report}");
    assert!(!report.contains("refuse"), "{report}");
}

/// A gateway key that is not set adds nothing to the problems of a file.
#[test]
fn a_gateway_key_that_is_not_set_adds_no_problem_to_the_others() {
    let text = "[providers.mystery]\ncredentials = [\"env:A\"]\n\n[server.auth]\n\
                keys = [\"env:GATE_A\"]\n";

    let problems = check(text, "c.toml", &nothing_set()).unwrap_err();

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("c.toml:1:12: provider `mystery`"));
}

/// A file without a gateway key loads, and with authentication on `serve`
/// serves apps only with access keys made on the web page: the report says
/// so, and the check passes.
#[test]
fn authentication_on_without_a_key_is_noted_not_refused() {
    let routing = "[providers.groq]\ncredentials = [\"env:A\"]\n";

    let report = check(routing, "c.toml", &nothing_set()).unwrap();

    assert!(
        report.contains("no key is listed: an app is served only with an access key"),
        "{report}"
    );
    let open = format!("{routing}\n[server.auth]\nenabled = false\n");
    let report = check(&open, "c.toml", &nothing_set()).unwrap();
    assert!(!report.contains("no key is listed"), "{report}");
}

/// A model of a side's list that the manifest of the entry's kind does not
/// list for that side is refused where it is written.
#[test]
fn a_model_the_manifest_does_not_list_is_a_problem_where_it_is_written() {
    let text = "[providers.groq]\ncredentials = [\"env:A\"]\n\
                stt_models = [\"whisper-large-v3\", \"nope\"]\n\
                tts_models = [\"whisper-large-v3\"]\n";

    assert_eq!(
        refused(text, "c.toml"),
        [
            "c.toml:3:35: provider `groq`: model `nope` in `stt_models` is not a speech-to-text \
             model the manifest of kind `groq` lists; its speech-to-text models are \
             `whisper-large-v3`, `whisper-large-v3-turbo`",
            "c.toml:4:15: provider `groq`: model `whisper-large-v3` in `tts_models` is not a \
             text-to-speech model the manifest of kind `groq` lists; its text-to-speech models \
             are `canopylabs/orpheus-v1-english`, `canopylabs/orpheus-arabic-saudi`",
        ]
    );
    // The kind is unknown: that is the problem, and its models are not
    // checked.
    let mystery = "[providers.mystery]\ncredentials = [\"env:A\"]\nstt_models = [\"m\"]\n";
    let problems = refused(mystery, "c.toml");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("no adapter has the kind"));
}

/// A model that may be a key pasted in the wrong place is not repeated;
/// its position says which it is.
#[test]
fn a_model_that_may_be_a_secret_is_not_shown() {
    let key = "gsk_Zq81kLmNoPqRsTuVwXyZ0123456789abcdef";
    let text = format!("[providers.groq]\ncredentials = [\"env:A\"]\ntts_models = [\"{key}\"]\n");

    let problems = refused(&text, "c.toml");

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with(
            "c.toml:3:15: provider `groq`: a model in `tts_models`, which is not shown because \
             it may be a secret, is not a text-to-speech model"
        ),
        "{problems:?}"
    );
    assert!(!problems[0].contains("gsk_"), "{problems:?}");
}

/// A key of the secrets file is reported with the file's own line.
#[test]
fn a_key_of_the_secrets_file_is_reported_as_there_or_missing() {
    use speakmux_core::config::{SecretsFile, WithSecrets};
    let text = "[providers.groq]\ncredentials = [\"env:CRED_A\", \"secret:GROQ_2\", \
                \"secret:GROQ_3\"]\n\n[server.auth]\nenabled = false\n";
    let mut secrets = SecretsFile::default();
    secrets.set("GROQ_2", "gsk_from_the_secrets_file");
    let env = set(&["CRED_A"]);
    let with = WithSecrets {
        env: &env,
        secrets: &secrets,
    };

    let report = check(text, "c.toml", &with).unwrap();

    assert!(report.contains("secret:GROQ_2 is set"), "{report}");
    assert!(report.contains("secret:GROQ_3 is not set"), "{report}");
    assert!(report.contains(
        "Environment variables: all 1 are set\nKeys missing from the secrets file (1 of 2): \
         GROQ_3\n"
    ));
    assert!(!report.contains("gsk_from"));
    secrets.set("GROQ_3", "gsk_another_key_value");
    let with = WithSecrets {
        env: &env,
        secrets: &secrets,
    };
    let report = check(text, "c.toml", &with).unwrap();
    assert!(
        report.contains("Keys of the secrets file: all 2 are there"),
        "{report}"
    );
}
