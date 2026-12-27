//! End-to-end checks of `telemetry`: what would be sent is shown before
//! anything is turned on, and a build without an address turns nothing on.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use home_common::Home;
#[cfg(feature = "fake-addresses")]
use home_common::Ran;

fn settings(home: &Home) -> String {
    std::fs::read_to_string(home.path("config.toml")).unwrap()
}

#[test]
fn without_an_address_it_shows_the_report_and_turns_nothing_on() {
    let home = Home::new();

    let shown = home.run(&["telemetry", "show"]);
    let refused = home.run(&["telemetry", "on"]);

    assert_eq!(shown.code, Some(0), "{shown:?}");
    assert!(shown.stdout.contains("are off"), "{shown:?}");
    assert!(shown.stdout.contains("\"stt\": \"0\""), "{shown:?}");
    assert_eq!(refused.code, Some(1), "{refused:?}");
    assert!(refused.stderr.contains("has no address"), "{refused:?}");
    assert!(!settings(&home).contains("[telemetry]"));
}

/// A build for tests takes the address from a variable.
#[cfg(feature = "fake-addresses")]
#[test]
fn it_is_turned_on_and_off_and_do_not_track_wins() {
    let home = Home::new();
    let run = |args: &[&str], more: &[(&str, &str)]| {
        let mut command = home.command(args);
        command
            .env("SPEAKMUX_TELEMETRY_ADDRESS", "http://127.0.0.1:9/report")
            .env_remove("DO_NOT_TRACK")
            .envs(more.iter().copied());
        Ran::of(command.output().unwrap())
    };

    let refused = run(&["telemetry", "on"], &[("DO_NOT_TRACK", "1")]);
    assert_eq!(refused.code, Some(1), "{refused:?}");
    assert!(refused.stderr.contains("DO_NOT_TRACK"), "{refused:?}");
    assert!(!settings(&home).contains("[telemetry]"));

    let on = run(&["telemetry", "on"], &[]);
    assert_eq!(on.code, Some(0), "{on:?}");
    assert!(on.stdout.contains("\"providers\": []"), "{on:?}");
    assert!(settings(&home).contains("[telemetry]\nenabled = true\n"));
    let shown = run(&["telemetry", "show", "--json"], &[("DO_NOT_TRACK", "1")]);
    let shown: serde_json::Value = serde_json::from_str(&shown.stdout).unwrap();
    assert_eq!(shown["enabled"], true);
    assert_eq!(shown["held"], "do_not_track");

    let off = run(&["telemetry", "off"], &[]);
    assert_eq!(off.code, Some(0), "{off:?}");
    assert!(settings(&home).contains("enabled = false"));
}

/// `setup --yes` takes every suggested answer, and this is not one.
#[cfg(feature = "fake-addresses")]
#[test]
fn a_setup_without_questions_does_not_turn_it_on() {
    let home = Home::new();
    let more = ["--stt-model", "zq-stt"];
    let added = home_common::Provider::new().add(&home, home_common::GOOD, &more);
    assert_eq!(added.code, Some(0), "{added:?}");

    let mut setup = home.command(&["setup", "--yes", "--no-start"]);
    setup.env("SPEAKMUX_TELEMETRY_ADDRESS", "http://127.0.0.1:9/report");
    let ran = Ran::of(setup.output().unwrap());

    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(!settings(&home).contains("[telemetry]"));
}
