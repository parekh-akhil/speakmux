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
    ];
    for (guide, text) in guides {
        let text = text.replace("\r\n", "\n");
        let examples: Vec<&str> = text
            .split("```toml\n")
            .skip(1)
            .filter_map(|after| after.split("```").next())
            .collect();
        assert!(examples.len() >= 2, "{guide} shows configuration files");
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
                 are `groq`, `openai_compatible`"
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

#[test]
fn a_gateway_key_that_is_not_set_is_a_problem_while_authentication_is_on() {
    let text = "[server.auth]\nkeys = [\"env:GATE_A\", \"env:GATE_B\", \"env:GATE_C\"]\n";

    let problems = check(text, "c.toml", &set(&["GATE_B"])).unwrap_err();

    assert_eq!(
        problems,
        [
            "c.toml:2:9: gateway key `env:GATE_A` in `[server.auth]`: environment variable `GATE_A` \
             is not set or is empty; authentication is on, so the server could not start",
            "c.toml:2:37: gateway key `env:GATE_C` in `[server.auth]`: environment variable `GATE_C` \
             is not set or is empty; authentication is on, so the server could not start",
        ]
    );
    assert!(!problems.concat().contains("sk-check-secret"));
    let all = set(&["GATE_A", "GATE_B", "GATE_C"]);
    assert!(check(text, "c.toml", &all).is_ok());
}

/// Keys that are not used need no variable.
#[test]
fn a_gateway_key_is_not_needed_while_authentication_is_off() {
    let text = "[server.auth]\nenabled = false\nkeys = [\"env:GATE_A\"]\n";

    let report = check(text, "c.toml", &nothing_set()).unwrap();

    assert!(report.contains("env:GATE_A is not set"), "{report}");
}

/// A gateway key that is not set comes with the other problems of a file
/// that loads, in file order.
#[test]
fn a_gateway_key_that_is_not_set_comes_with_the_other_problems() {
    let text = "[providers.mystery]\ncredentials = [\"env:A\"]\n\n[server.auth]\n\
                keys = [\"env:GATE_A\"]\n";

    let problems = check(text, "c.toml", &nothing_set()).unwrap_err();

    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].starts_with("c.toml:1:12: provider `mystery`"));
    assert!(problems[1].starts_with("c.toml:5:9: gateway key `env:GATE_A`"));
}

/// A file without a gateway key loads, but with authentication on the
/// server could not start, so the check refuses it; turning authentication
/// off on a loopback address is the other way.
#[test]
fn authentication_on_without_a_key_is_a_problem() {
    let routing = "[providers.groq]\ncredentials = [\"env:A\"]\n";

    let problems = check(routing, "c.toml", &nothing_set()).unwrap_err();

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("c.toml: authentication is on"),
        "{problems:?}"
    );
    assert!(problems[0].contains("no gateway key is listed"));
    let open = format!("{routing}\n[server.auth]\nenabled = false\n");
    assert!(check(&open, "c.toml", &nothing_set()).is_ok());
}

/// A model of `models` that the manifest of the entry's kind does not list
/// is refused where it is written.
#[test]
fn a_model_the_manifest_does_not_list_is_a_problem_where_it_is_written() {
    let text = "[providers.groq]\ncredentials = [\"env:A\"]\n\
                models = [\"whisper-large-v3\", \"nope\"]\n";

    assert_eq!(
        refused(text, "c.toml"),
        [
            "c.toml:3:31: provider `groq`: model `nope` in `models` is not one the manifest of \
             kind `groq` lists; it lists `whisper-large-v3`, `whisper-large-v3-turbo`, \
             `canopylabs/orpheus-v1-english`, `canopylabs/orpheus-arabic-saudi`"
        ]
    );
    // The kind is unknown: that is the problem, and its models are not
    // checked.
    let mystery = "[providers.mystery]\ncredentials = [\"env:A\"]\nmodels = [\"m\"]\n";
    let problems = refused(mystery, "c.toml");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("no adapter has the kind"));
}
