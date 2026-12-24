//! End-to-end checks of `setup` and of `speakmux` alone. The questions need a
//! terminal, so these take the suggested answers with `--yes`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use home_common::{GOOD, Home, Provider};

fn settings(home: &Home) -> String {
    std::fs::read_to_string(home.path("config.toml")).unwrap()
}

#[test]
fn setup_makes_what_is_missing_and_nothing_twice() {
    let home = Home::new();
    let more = ["--stt-model", "zq-stt", "--tts-model", "zq-tts"];
    let added = Provider::new().add(&home, GOOD, &more);
    assert_eq!(added.code, Some(0), "{added:?}");

    let set_up = home.run(&["setup", "--yes", "--app", "zq-app"]);
    let ended = home.run(&["status", "--json"]);
    let again = home.run(&["setup", "--yes"]);
    let stopped = home.run(&["stop"]);

    assert_eq!(set_up.code, Some(0), "{set_up:?}");
    for part in ["is running at", "/v1", "default-stt, default-tts", "smx_"] {
        assert!(set_up.stdout.contains(part), "`{part}` in {set_up:?}");
    }
    assert!(ended.stdout.contains("\"routes\": 2"), "{ended:?}");
    assert_eq!(stopped.code, Some(0), "{stopped:?}");
    let text = settings(&home);
    assert!(text.contains("targets = [\"local/zq-stt\"]"), "{text}");
    assert!(text.contains("targets = [\"local/zq-tts\"]"), "{text}");

    assert_eq!(again.code, Some(0), "{again:?}");
    assert!(!again.stdout.contains("smx_"), "{again:?}");
    assert_eq!(text.matches("[chains.default-stt]").count(), 1, "{text}");
    let keys = home.run(&["key", "list"]);
    assert_eq!(keys.stdout.lines().count(), 1, "{keys:?}");
}

#[test]
fn setup_of_a_script_names_what_it_needs_and_makes_nothing() {
    let home = Home::new();
    std::fs::remove_file(home.path("config.toml")).unwrap();
    for (args, needs) in [
        (&["setup"][..], "`--yes`"),
        (&["setup", "--yes"], "`--provider`"),
    ] {
        let ran = home.run(args);
        assert_eq!(ran.code, Some(1), "{ran:?}");
        assert!(ran.stderr.contains(needs), "{ran:?}");
        assert!(!home.path("config.toml").exists());
    }
}

#[test]
fn speakmux_alone_says_what_to_do_next() {
    let home = Home::new();
    let stopped = home.run(&[]);
    assert_eq!(stopped.code, Some(0));
    assert!(stopped.stdout.contains("speakmux start"), "{stopped:?}");
    assert!(stopped.stdout.contains("speakmux help"), "{stopped:?}");

    std::fs::remove_file(home.path("config.toml")).unwrap();
    let new = home.run(&[]);
    assert_eq!(new.code, Some(0));
    assert!(new.stdout.contains("speakmux setup"), "{new:?}");
}
