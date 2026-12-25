//! Changes to the text of a configuration keep its comments and layout.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::edit::{Change, RouteSwitch, apply};
use speakmux_core::config::{ChainKind, SecretRef, load};

const FILE: &str = r#"# My gateway. Comments stay.

[providers.groq]
kind = "groq"   # the fast one
credentials = ["env:GROQ_KEY"]

[providers.other]
kind = "openai_compatible"
base_url = "http://127.0.0.1:9000/v1"
credentials = ["env:OTHER_KEY"]

# Transcription, fastest first.
[chains.fast]
kind = "stt"
deadline_ms = 30000

# First step.
[[chains.fast.steps]]
targets = ["groq/whisper-large-v3-turbo", "other/whisper-1"]

# Second step.
[[chains.fast.steps]]
targets = ["groq/whisper-large-v3"]

[server.auth]
enabled = false
"#;

fn key(text: &str) -> SecretRef {
    SecretRef::parse(text).unwrap()
}

fn edited(changes: &[Change]) -> String {
    let text = apply(FILE, changes).unwrap();
    load(&text, "config.toml").expect("the edited file loads");
    text
}

#[test]
fn nothing_changed_gives_the_same_text() {
    assert_eq!(apply(FILE, &[]).unwrap(), FILE);
}

#[test]
fn a_key_is_added_and_removed_and_every_comment_stays() {
    let text = edited(&[Change::AddKey {
        service: "groq".into(),
        key: key("secret:GROQ_KEY_2"),
    }]);
    assert!(
        text.contains(r#"credentials = ["env:GROQ_KEY", "secret:GROQ_KEY_2"]"#),
        "{text}"
    );
    assert!(text.contains("kind = \"groq\"   # the fast one"));
    assert!(text.contains("# My gateway. Comments stay."));
    let back = apply(
        &text,
        &[Change::RemoveKey {
            service: "groq".into(),
            key: key("secret:GROQ_KEY_2"),
        }],
    )
    .unwrap();
    assert_eq!(back, FILE);
}

#[test]
fn a_key_listed_twice_or_not_listed_is_refused() {
    let twice = apply(
        FILE,
        &[Change::AddKey {
            service: "groq".into(),
            key: key("env:GROQ_KEY"),
        }],
    );
    assert_eq!(
        twice.unwrap_err().to_string(),
        "service `groq` already has the key `env:GROQ_KEY`"
    );
    let missing = apply(
        FILE,
        &[Change::RemoveKey {
            service: "groq".into(),
            key: key("env:NOPE"),
        }],
    );
    assert_eq!(
        missing.unwrap_err().to_string(),
        "service `groq` has no key `env:NOPE`"
    );
    let no_service = apply(
        FILE,
        &[Change::AddKey {
            service: "nope".into(),
            key: key("env:NOPE"),
        }],
    );
    assert_eq!(
        no_service.unwrap_err().to_string(),
        "there is no service `nope`"
    );
}

#[test]
fn a_new_service_comes_after_the_last_one() {
    let text = edited(&[Change::AddService {
        name: "groq_2".into(),
        kind: "groq".into(),
        base_url: None,
        display_name: Some("Groq, second account".into()),
        key: Some(key("secret:GROQ_2")),
    }]);
    let service = text.find("[providers.groq_2]").unwrap();
    let other = text.find("[providers.other]").unwrap();
    let chains = text.find("# Transcription, fastest first.").unwrap();
    assert!(other < service && service < chains, "{text}");
    assert!(text.contains(
        "[providers.groq_2]\ndisplay_name = \"Groq, second account\"\nkind = \"groq\"\ncredentials = [\"secret:GROQ_2\"]\n"
    ), "{text}");
    let config = load(&text, "config.toml").unwrap();
    assert_eq!(config.providers["groq_2"].kind, "groq");
}

#[test]
fn the_models_of_this_computer_are_added_without_a_key() {
    let text = edited(&[Change::AddService {
        name: "local".into(),
        kind: "local".into(),
        base_url: None,
        display_name: None,
        key: None,
    }]);
    assert!(
        text.contains("[providers.local]\nkind = \"local\"\n\n"),
        "{text}"
    );
}

#[test]
fn a_service_is_added_to_a_file_without_any() {
    let text = apply(
        "[server]\nlisten = \"127.0.0.1:8080\"\n",
        &[Change::AddService {
            name: "groq".into(),
            kind: "groq".into(),
            base_url: None,
            display_name: None,
            key: Some(key("env:GROQ_KEY")),
        }],
    )
    .unwrap();
    let config = load(&text, "config.toml").unwrap();
    assert_eq!(
        config.providers["groq"].credentials,
        vec![key("env:GROQ_KEY")]
    );
}

#[test]
fn a_service_that_exists_is_not_added_again_and_one_is_removed() {
    let again = apply(
        FILE,
        &[Change::AddService {
            name: "groq".into(),
            kind: "groq".into(),
            base_url: None,
            display_name: None,
            key: Some(key("env:X")),
        }],
    );
    assert_eq!(
        again.unwrap_err().to_string(),
        "there is already a service `groq`"
    );
    let text = apply(
        FILE,
        &[Change::RemoveService {
            name: "other".into(),
        }],
    )
    .unwrap();
    assert!(!text.contains("[providers.other]"));
    assert!(text.contains("[providers.groq]"));
}

#[test]
fn a_service_is_removed_with_its_own_prices_and_no_others() {
    let tables = "\n[prices.\"other/whisper-1\"]\nunit = \"usd_per_audio_hour\"\namount = 0.1\n\
                  as_of = \"2026-12-21\"\n\n[prices.\"groq/whisper-large-v3\"]\n\
                  unit = \"usd_per_audio_hour\"\namount = 0.2\nas_of = \"2026-12-21\"\n";
    let inline = "\n[prices]\n\"other/whisper-1\" = { unit = \"usd_per_audio_hour\", \
                  amount = 0.1, as_of = \"2026-12-21\" }\n\"groq/whisper-large-v3\" = { \
                  unit = \"usd_per_audio_hour\", amount = 0.2, as_of = \"2026-12-21\" }\n";
    for prices in [tables, inline] {
        // A route that uses the service changes first.
        let file = format!("{FILE}{prices}").replace(", \"other/whisper-1\"]", "]");
        load(&file, "config.toml").unwrap();

        let text = apply(
            &file,
            &[Change::RemoveService {
                name: "other".into(),
            }],
        )
        .unwrap();

        let config = load(&text, "config.toml").unwrap_or_else(|errors| panic!("{errors}"));
        assert!(!config.providers.contains_key("other"));
        assert!(config.prices.get("other", "whisper-1").is_none());
        assert!(config.prices.get("groq", "whisper-large-v3").is_some());
    }
}

#[test]
fn display_names_are_set_and_removed() {
    let text = edited(&[
        Change::ServiceDisplayName {
            service: "groq".into(),
            display_name: Some("Groq \"work\"".into()),
        },
        Change::RouteDisplayName {
            route: "fast".into(),
            display_name: Some("Fast transcription".into()),
        },
    ]);
    let config = load(&text, "config.toml").unwrap();
    assert_eq!(
        config.providers["groq"].display_name.as_deref(),
        Some("Groq \"work\"")
    );
    let back = apply(
        &text,
        &[
            Change::ServiceDisplayName {
                service: "groq".into(),
                display_name: Some("  ".into()),
            },
            Change::RouteDisplayName {
                route: "fast".into(),
                display_name: None,
            },
        ],
    )
    .unwrap();
    assert_eq!(back, FILE);
}

#[test]
fn steps_move_with_their_comments() {
    let text = edited(&[Change::MoveStep {
        route: "fast".into(),
        from: 1,
        to: 0,
    }]);
    let second = text
        .find("# Second step.\n[[chains.fast.steps]]\ntargets = [\"groq/whisper-large-v3\"]")
        .unwrap();
    let first = text.find("# First step.").unwrap();
    assert!(second < first, "{text}");
    let back = apply(
        &text,
        &[Change::MoveStep {
            route: "fast".into(),
            from: 1,
            to: 0,
        }],
    )
    .unwrap();
    assert_eq!(back, FILE);
}

#[test]
fn targets_move_within_a_step() {
    let text = edited(&[Change::MoveTarget {
        route: "fast".into(),
        step: 0,
        from: 1,
        to: 0,
    }]);
    assert!(
        text.contains(r#"targets = ["other/whisper-1", "groq/whisper-large-v3-turbo"]"#),
        "{text}"
    );
    let out = apply(
        FILE,
        &[Change::MoveTarget {
            route: "fast".into(),
            step: 1,
            from: 0,
            to: 1,
        }],
    );
    assert_eq!(
        out.unwrap_err().to_string(),
        "step 2 of route `fast` has no target 2"
    );
    let no_step = apply(
        FILE,
        &[Change::MoveStep {
            route: "fast".into(),
            from: 0,
            to: 2,
        }],
    );
    assert_eq!(
        no_step.unwrap_err().to_string(),
        "route `fast` has 2 steps, so it has no step 3"
    );
}

#[test]
fn inline_steps_move_too() {
    let file = "[providers.groq]\nkind = \"groq\"\ncredentials = [\"env:K\"]\n\n[chains.a]\nkind = \"stt\"\ndeadline_ms = 30000\nsteps = [{ targets = [\"groq/whisper-large-v3\"] }, { targets = [\"groq/whisper-large-v3-turbo\"] }]\n";
    let text = apply(
        file,
        &[Change::MoveStep {
            route: "a".into(),
            from: 0,
            to: 1,
        }],
    )
    .unwrap();
    let config = load(&text, "config.toml").unwrap();
    let first = &config.chains["a"].steps[0].targets[0];
    assert_eq!(first.model, "whisper-large-v3-turbo");
}

#[test]
fn a_switch_is_written_in_the_route_or_in_its_own_table() {
    let text = edited(&[Change::Switch {
        route: "fast".into(),
        switch: RouteSwitch::Retry,
        on: false,
    }]);
    assert!(
        text.contains("deadline_ms = 30000\nretry.enabled = false\n"),
        "{text}"
    );
    let config = load(&text, "config.toml").unwrap();
    assert!(!config.effective("fast").unwrap().retry.enabled);
    let file =
        "[chains.a]\nkind = \"stt\"\nsteps = []\n\n[chains.a.health]\nenabled = true # keep\n";
    let text = apply(
        file,
        &[Change::Switch {
            route: "a".into(),
            switch: RouteSwitch::Health,
            on: false,
        }],
    )
    .unwrap();
    assert_eq!(
        text,
        "[chains.a]\nkind = \"stt\"\nsteps = []\n\n[chains.a.health]\nenabled = false # keep\n"
    );
}

#[test]
fn a_file_that_is_not_toml_or_a_route_that_does_not_exist_is_refused() {
    assert_eq!(
        apply("[oops", &[]).unwrap_err().to_string(),
        "the configuration is not TOML"
    );
    let out = apply(
        FILE,
        &[Change::RouteDisplayName {
            route: "slow".into(),
            display_name: None,
        }],
    );
    assert_eq!(out.unwrap_err().to_string(), "there is no route `slow`");
}

#[test]
fn a_change_has_a_kind_and_its_debug_shows_no_name() {
    let change = Change::AddKey {
        service: "groq".into(),
        key: key("secret:PRIVATE_NAME"),
    };
    assert_eq!(change.kind(), "add_key");
    assert_eq!(format!("{change:?}"), "add_key");
}

#[test]
fn keys_are_required_or_not_in_server_auth_and_its_comments_stay() {
    let on = edited(&[Change::RequireKeys { on: true }]);
    assert!(on.contains("[server.auth]\nenabled = true\n"), "{on}");
    assert_eq!(
        apply(&on, &[Change::RequireKeys { on: false }]).unwrap(),
        FILE
    );

    let commented = "[server.auth]\nenabled = false # for now\nkeys = []\n";
    assert_eq!(
        apply(commented, &[Change::RequireKeys { on: true }]).unwrap(),
        "[server.auth]\nenabled = true # for now\nkeys = []\n"
    );
}

#[test]
fn requiring_keys_makes_server_auth_when_the_file_has_none() {
    let text = "[providers.groq]\ncredentials = [\"env:A\"]\n";

    let on = apply(text, &[Change::RequireKeys { on: false }]).unwrap();

    assert_eq!(
        on,
        "[providers.groq]\ncredentials = [\"env:A\"]\n\n[server.auth]\nenabled = false\n"
    );
    load(&on, "config.toml").expect("the edited file loads");

    let dotted = "[server]\nauth.enabled = true\n";
    assert_eq!(
        apply(dotted, &[Change::RequireKeys { on: false }]).unwrap(),
        "[server]\nauth.enabled = false\n"
    );
}

#[test]
fn a_target_is_added_at_the_end_of_a_step_once() {
    let text = edited(&[Change::AddTarget {
        route: "fast".into(),
        step: 1,
        target: "other/whisper-1".into(),
    }]);
    assert!(
        text.contains(r#"targets = ["groq/whisper-large-v3", "other/whisper-1"]"#),
        "{text}"
    );
    assert!(text.contains("# Second step."), "{text}");
    let twice = apply(
        FILE,
        &[Change::AddTarget {
            route: "fast".into(),
            step: 0,
            target: "other/whisper-1".into(),
        }],
    );
    assert_eq!(
        twice.unwrap_err().to_string(),
        "step 1 of route `fast` already has the target `other/whisper-1`"
    );
    let no_step = apply(
        FILE,
        &[Change::AddTarget {
            route: "fast".into(),
            step: 2,
            target: "other/whisper-1".into(),
        }],
    );
    assert_eq!(
        no_step.unwrap_err().to_string(),
        "route `fast` has no step 3"
    );
}

#[test]
fn a_target_is_replaced_in_its_place() {
    let text = edited(&[Change::ReplaceTarget {
        route: "fast".into(),
        step: 0,
        place: 0,
        to: "groq/whisper-large-v3".into(),
    }]);
    assert!(
        text.contains(r#"targets = ["groq/whisper-large-v3", "other/whisper-1"]"#),
        "{text}"
    );
    let same = edited(&[Change::ReplaceTarget {
        route: "fast".into(),
        step: 0,
        place: 1,
        to: "other/whisper-1".into(),
    }]);
    assert_eq!(same, FILE);
    let taken = apply(
        FILE,
        &[Change::ReplaceTarget {
            route: "fast".into(),
            step: 0,
            place: 0,
            to: "other/whisper-1".into(),
        }],
    );
    assert_eq!(
        taken.unwrap_err().to_string(),
        "step 1 of route `fast` already has the target `other/whisper-1`"
    );
    let out = apply(
        FILE,
        &[Change::ReplaceTarget {
            route: "fast".into(),
            step: 1,
            place: 1,
            to: "other/whisper-1".into(),
        }],
    );
    assert_eq!(
        out.unwrap_err().to_string(),
        "step 2 of route `fast` has no target 2"
    );
}

#[test]
fn the_models_of_a_service_are_set_and_removed_and_its_comments_stay() {
    let text = edited(&[Change::ServiceModels {
        service: "other".into(),
        side: ChainKind::Stt,
        models: Some(vec!["whisper-1".into(), "whisper-small".into()]),
    }]);
    assert!(
        text.contains(r#"stt_models = ["whisper-1", "whisper-small"]"#),
        "{text}"
    );
    let changed = apply(
        &text,
        &[Change::ServiceModels {
            service: "other".into(),
            side: ChainKind::Stt,
            models: Some(vec!["whisper-1".into()]),
        }],
    )
    .unwrap();
    assert!(
        changed.contains(r#"stt_models = ["whisper-1"]"#),
        "{changed}"
    );
    let removed = apply(
        &changed,
        &[Change::ServiceModels {
            service: "other".into(),
            side: ChainKind::Stt,
            models: None,
        }],
    )
    .unwrap();
    assert_eq!(removed, FILE);
    let tts = edited(&[Change::ServiceModels {
        service: "groq".into(),
        side: ChainKind::Tts,
        models: Some(Vec::new()),
    }]);
    assert!(tts.contains("tts_models = []"), "{tts}");
    assert!(tts.contains("# the fast one"), "{tts}");
    let nobody = apply(
        FILE,
        &[Change::ServiceModels {
            service: "nobody".into(),
            side: ChainKind::Tts,
            models: None,
        }],
    );
    assert_eq!(
        nobody.unwrap_err().to_string(),
        "there is no service `nobody`"
    );
}

#[test]
fn a_key_of_a_variable_is_named_in_the_secrets_file_wherever_it_stands() {
    let text = "[providers.a]\nkind = \"groq\"\ncredentials = [\"env:K\", \"env:K2\"] # mine\n\n\
                [server.auth]\nkeys = [\n  \"env:K\", # app\n]\n\n\
                [billing.openai]\nadmin_key = \"env:K\"\n";
    let import = |name: &str| {
        let name = name.to_owned();
        apply(text, &[Change::ImportKey { name }])
    };

    assert_eq!(
        import("K").unwrap(),
        text.replace("\"env:K\"", "\"secret:K\"")
    );
    assert!(import("K3").is_err());
    assert!(import("not a name").is_err());
}

#[test]
fn a_route_is_added_after_the_others_and_loads() {
    let add = |text: &str, name: &str| {
        let change = Change::AddRoute {
            name: name.to_owned(),
            kind: ChainKind::Stt,
            targets: vec!["groq/b".to_owned(), "groq/a".to_owned()],
        };
        apply(text, &[change])
    };
    let provider = "[providers.groq]\ncredentials = [\"env:K\"]\n";
    let first = add(provider, "one").unwrap();
    let text = format!("{first}\n[usage] # kept last\nenabled = true\n");

    let second = add(&text, "two").unwrap();

    let route = |name: &str| {
        format!(
            "\n[chains.{name}]\nkind = \"stt\"\ndeadline_ms = 60000\n\n\
             [[chains.{name}.steps]]\ntargets = [\"groq/b\", \"groq/a\"]\n"
        )
    };
    let expected = format!(
        "{provider}{}{}\n[usage] # kept last\nenabled = true\n",
        route("one"),
        route("two")
    );
    assert_eq!(second, expected);
    assert_eq!(load(&second, "c.toml").unwrap().chains.len(), 2);
    assert!(add(&second, "two").is_err());
}
