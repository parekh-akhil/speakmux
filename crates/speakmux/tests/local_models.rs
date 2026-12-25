//! `speakmux model`: what it says of the models for this computer, while a
//! gateway runs and while none does. Only the live test downloads one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use std::process::Stdio;

use home_common::{Home, Ran};

/// `speakmux` with `args` and nobody to answer a question.
fn unasked(home: &Home, args: &[&str]) -> Ran {
    let mut command = home.command(args);
    Ran::of(command.stdin(Stdio::null()).output().unwrap())
}

fn state(home: &Home, name: &str) -> String {
    let ran = home.run(&["model", "list", "--json"]);
    let list: serde_json::Value =
        serde_json::from_str(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"));
    let models = list["models"].as_array().unwrap();
    let model = models.iter().find(|model| model["name"] == name).unwrap();
    model["state"].as_str().unwrap().to_owned()
}

fn the_models_are_named_and_none_comes_unasked(home: &Home) {
    let list = home.run(&["model", "list"]);
    assert_eq!(list.code, Some(0), "{list:?}");
    let folder = home.path("models").display().to_string();
    assert!(list.stdout.contains(&folder), "{list:?}");
    for name in ["whisper-turbo", "omnilingual-1b", "supertonic-3"] {
        assert!(list.stdout.contains(name), "{list:?}");
        assert_eq!(state(home, name), "absent");
    }

    let built_in = cfg!(feature = "local-speech");
    assert_eq!(list.stdout.contains("built without speech"), !built_in);
    let unsure = unasked(home, &["model", "get", "supertonic-3"]);
    assert_eq!(unsure.code, Some(1), "{unsure:?}");
    if built_in {
        assert!(unsure.stderr.contains("OpenRAIL-M"), "{unsure:?}");
        assert!(unsure.stderr.contains("129 MB"), "{unsure:?}");
        assert!(unsure.stderr.contains("add `--yes`"), "{unsure:?}");
        let other = home.run(&["model", "get", "whisper-huge", "--yes"]);
        assert_eq!(other.code, Some(1), "{other:?}");
        assert!(
            other.stderr.contains("no model `whisper-huge`"),
            "{other:?}"
        );
    } else {
        assert!(unsure.stderr.contains("built without speech"), "{unsure:?}");
    }

    let nothing = home.run(&["model", "remove", "supertonic-3"]);
    assert_eq!(nothing.code, Some(0), "{nothing:?}");
    assert!(nothing.stdout.contains("is not on this computer"));
    let other = home.run(&["model", "remove", "whisper-huge", "--yes"]);
    assert_eq!(other.code, Some(1), "{other:?}");
    assert!(!home.path("models").exists());
}

#[test]
fn models_are_listed_while_no_gateway_runs() {
    the_models_are_named_and_none_comes_unasked(&Home::new());
}

#[test]
fn models_are_listed_while_a_gateway_runs() {
    let home = Home::new();
    let _serving = home.serve();
    the_models_are_named_and_none_comes_unasked(&home);
}

/// Downloads the smallest model from its real address, 129 MB, by the command
/// and then by a gateway.
#[cfg(feature = "local-speech")]
#[test]
#[ignore = "downloads 258 MB"]
fn live_a_model_is_downloaded_and_removed() {
    let home = Home::new();
    for runs in [false, true] {
        let _serving = runs.then(|| home.serve());
        let got = home.run(&["model", "get", "supertonic-3", "--yes"]);
        assert_eq!(got.code, Some(0), "{got:?}");
        assert!(got.stdout.contains("supertonic-3 is ready"), "{got:?}");
        assert_eq!(state(&home, "supertonic-3"), "ready");
        let removed = home.run(&["model", "remove", "supertonic-3", "--yes"]);
        assert_eq!(removed.code, Some(0), "{removed:?}");
        assert_eq!(state(&home, "supertonic-3"), "absent");
    }
}
