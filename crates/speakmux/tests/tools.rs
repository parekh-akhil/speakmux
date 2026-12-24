//! End-to-end checks of `models`, `voices`, `say`, `transcribe` and `usage`,
//! against a server of the test in place of a provider.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use std::time::Instant;

use home_common::{BOUND, GOOD, HEARD, Home, Provider, sound};

/// A home folder with a provider and the two routes of `setup`.
fn set_up() -> Home {
    let home = Home::new();
    let more = ["--stt-model", "zq-stt", "--tts-model", "zq-tts"];
    let added = Provider::new().add(&home, GOOD, &more);
    assert_eq!(added.code, Some(0), "{added:?}");
    let routes = home.run(&["setup", "--yes", "--no-start"]);
    assert_eq!(routes.code, Some(0), "{routes:?}");
    home
}

#[test]
fn a_text_is_spoken_and_a_clip_written_down() {
    let home = set_up();
    let clip = home.path("zq.wav");
    let clip = clip.to_str().unwrap();
    let speak = ["say", "zq text", "--out", clip, "--voice", "zq"];
    let stopped = home.run(&speak);
    assert_eq!(stopped.code, Some(1));
    assert!(stopped.stderr.contains("speakmux start"), "{stopped:?}");

    let _serving = home.serve();
    let voiceless = home.run(&speak[..4]);
    assert_eq!(voiceless.code, Some(1));
    assert!(voiceless.stderr.contains("`--voice`"), "{voiceless:?}");
    let spoken = home.run(&speak);
    assert_eq!(spoken.code, Some(0), "{spoken:?}");
    assert!(spoken.stdout.contains("local/zq-tts"), "{spoken:?}");
    assert_eq!(std::fs::read(clip).unwrap(), sound());

    let written = home.run(&["transcribe", clip]);
    assert_eq!(written.code, Some(0), "{written:?}");
    assert_eq!(written.stdout, format!("{HEARD}\n"));
    assert!(written.stderr.contains("local/zq-stt"), "{written:?}");
    let unknown = home.run(&["transcribe", clip, "--model", "zq/none"]);
    assert_eq!(unknown.code, Some(1), "{unknown:?}");

    // The usage log is written a moment after an answer.
    let until = Instant::now() + BOUND;
    let used = loop {
        let used = home.run(&["usage", "--days", "1"]);
        if used.stdout.contains("local/zq-tts") && used.stdout.contains("local/zq-stt") {
            break used;
        }
        assert!(Instant::now() < until, "{used:?}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert_eq!(used.code, Some(0));
}

#[test]
fn models_and_voices_are_listed_while_none_runs() {
    let home = set_up();
    let models = home.run(&["models"]);
    assert_eq!(models.code, Some(0), "{models:?}");
    for name in ["default-stt", "default-tts", "local/zq-stt", "local/zq-tts"] {
        assert!(models.stdout.contains(name), "`{name}` in {models:?}");
    }
    let listed = home.run(&["models", "--json"]);
    let listed: serde_json::Value = serde_json::from_str(&listed.stdout).unwrap();
    assert_eq!(listed["data"].as_array().unwrap().len(), 4);

    let none = home.run(&["voices"]);
    assert_eq!(none.code, Some(0), "{none:?}");
    assert!(none.stdout.contains("lists no voices"), "{none:?}");
    let wrong = home.run(&["voices", "local/zq-stt"]);
    assert_eq!(wrong.code, Some(1), "{wrong:?}");
    let used = home.run(&["usage"]);
    assert!(used.stdout.starts_with("No request"), "{used:?}");
    assert!(!used.stdout.contains("not logged"), "{used:?}");
}

#[test]
fn the_voices_of_a_route_are_those_of_its_providers() {
    let home = Home::new();
    let config = "[providers.groq]\ncredentials = [\"env:ZQ\"]\n\n\
                  [chains.default-tts]\nkind = \"tts\"\ndeadline_ms = 1000\n\n\
                  [[chains.default-tts.steps]]\ntargets = [\"groq/canopylabs/orpheus-v1-english\"]\n";
    std::fs::write(home.path("config.toml"), config).unwrap();
    let copied = home
        .command(&["provider", "import-keys", "--yes"])
        .env("ZQ", "zq-key")
        .output()
        .unwrap();
    assert!(copied.status.success(), "{copied:?}");

    let voices = home.run(&["voices"]);

    assert_eq!(voices.code, Some(0), "{voices:?}");
    assert!(voices.stdout.contains("From groq/canopylabs"), "{voices:?}");
    assert!(voices.stdout.contains("troy"), "{voices:?}");
}
