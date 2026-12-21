//! Changes to voice aliases, a route's defaults, `[language]` and the rupee
//! rate of `[usage]` keep the comments and layout of the file, and give a
//! file that loads.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::edit::{Change, LanguageSwitch, apply};
use speakmux_core::config::{DEFAULT_INR_PER_USD, load};

const FILE: &str = r#"# Voices for the shop.

[providers.groq]
credentials = ["env:GROQ_KEY"]

[providers.local]
kind = "openai_compatible"
base_url = "http://127.0.0.1:9000/v1"
credentials = ["env:LOCAL_KEY"]
tts_models = ["piper-en"]

[chains.speak]
kind = "tts"
deadline_ms = 30000
default_voice = "narrator"   # the house voice
[[chains.speak.steps]]
targets = ["groq/canopylabs/orpheus-v1-english", "local/piper-en"]

# The house voice on each service.
[voices.aliases.narrator]
"groq/canopylabs/orpheus-v1-english" = "troy"
local = { default = "anna", hi = "asha" }

[server.auth]
enabled = false
"#;

fn edited(changes: &[Change]) -> String {
    let text = apply(FILE, changes).unwrap();
    load(&text, "config.toml").unwrap();
    text
}

fn refused(changes: &[Change]) -> String {
    apply(FILE, changes).unwrap_err().to_string()
}

#[test]
fn an_alias_is_added_with_a_voice_for_each_service() {
    let text = edited(&[Change::AddAlias {
        name: "news".to_owned(),
        voices: vec![
            (
                "groq/canopylabs/orpheus-v1-english".to_owned(),
                "hannah".to_owned(),
            ),
            ("local".to_owned(), "jenny".to_owned()),
        ],
    }]);

    assert!(text.contains("[voices.aliases.news]\n"), "{text}");
    assert!(
        text.contains("\"groq/canopylabs/orpheus-v1-english\" = \"hannah\""),
        "{text}"
    );
    assert!(!text.contains("[voices.aliases]\n"), "{text}");
    let config = load(&text, "config.toml").unwrap();
    assert_eq!(config.voices.aliases.len(), 2);
    assert!(text.starts_with("# Voices for the shop."));
}

#[test]
fn an_alias_is_added_to_a_file_without_voices() {
    let plain = FILE
        .split("# The house voice")
        .next()
        .unwrap()
        .replace("default_voice = \"narrator\"   # the house voice\n", "");
    let text = apply(
        &plain,
        &[Change::AddAlias {
            name: "news".to_owned(),
            voices: vec![("local".to_owned(), "jenny".to_owned())],
        }],
    )
    .unwrap();

    assert!(
        text.contains("[voices.aliases.news]\nlocal = \"jenny\""),
        "{text}"
    );
    assert!(!text.contains("[voices]\n"), "{text}");
    assert_eq!(load(&text, "config.toml").unwrap().voices.aliases.len(), 1);
}

#[test]
fn an_alias_that_exists_or_has_no_voice_is_refused() {
    let twice = refused(&[Change::AddAlias {
        name: "narrator".to_owned(),
        voices: vec![("local".to_owned(), "jenny".to_owned())],
    }]);
    let empty = refused(&[Change::AddAlias {
        name: "news".to_owned(),
        voices: Vec::new(),
    }]);

    assert!(twice.contains("already an alias `narrator`"), "{twice}");
    assert!(empty.contains("at least one service"), "{empty}");
}

#[test]
fn a_renamed_alias_takes_its_display_name_and_the_default_voice_with_it() {
    let text = edited(&[
        Change::AliasDisplayName {
            alias: "narrator".to_owned(),
            display_name: Some("House voice".to_owned()),
        },
        Change::RenameAlias {
            from: "narrator".to_owned(),
            to: "house".to_owned(),
        },
    ]);

    let config = load(&text, "config.toml").unwrap();
    assert!(config.voices.aliases.contains_key("house"));
    assert!(!config.voices.aliases.contains_key("narrator"));
    assert_eq!(config.voices.display_names["house"], "House voice");
    assert_eq!(
        config.chains["speak"].default_voice.as_deref(),
        Some("house")
    );
    assert!(
        text.contains("default_voice = \"house\"   # the house voice"),
        "{text}"
    );
    assert!(
        text.contains("# The house voice on each service."),
        "{text}"
    );
}

#[test]
fn an_alias_in_use_as_a_default_voice_is_not_removed() {
    let message = refused(&[Change::RemoveAlias {
        name: "narrator".to_owned(),
    }]);
    let text = edited(&[
        Change::RouteVoice {
            route: "speak".to_owned(),
            voice: None,
        },
        Change::AliasDisplayName {
            alias: "narrator".to_owned(),
            display_name: Some("House voice".to_owned()),
        },
        Change::RemoveAlias {
            name: "narrator".to_owned(),
        },
    ]);

    assert!(message.contains("route `speak`"), "{message}");
    let config = load(&text, "config.toml").unwrap();
    assert!(config.voices.aliases.is_empty());
    assert!(config.voices.display_names.is_empty());
    assert!(!text.contains("display_names"), "{text}");
}

#[test]
fn a_voice_is_set_for_one_service_and_a_table_of_languages_keeps_its_languages() {
    let text = edited(&[
        Change::AliasVoice {
            alias: "narrator".to_owned(),
            target: "groq/canopylabs/orpheus-v1-english".to_owned(),
            voice: Some("hannah".to_owned()),
        },
        Change::AliasVoice {
            alias: "narrator".to_owned(),
            target: "local".to_owned(),
            voice: Some("jenny".to_owned()),
        },
    ]);

    assert!(
        text.contains("\"groq/canopylabs/orpheus-v1-english\" = \"hannah\""),
        "{text}"
    );
    assert!(
        text.contains("local = { default = \"jenny\", hi = \"asha\" }"),
        "{text}"
    );
}

#[test]
fn a_voice_is_removed_for_one_service() {
    let text = edited(&[Change::AliasVoice {
        alias: "narrator".to_owned(),
        target: "local".to_owned(),
        voice: None,
    }]);
    let missing = refused(&[Change::AliasVoice {
        alias: "narrator".to_owned(),
        target: "groq".to_owned(),
        voice: None,
    }]);

    assert!(!text.contains("asha"), "{text}");
    assert!(missing.contains("no voice for `groq`"), "{missing}");
}

#[test]
fn a_route_gets_and_loses_its_default_voice_and_language() {
    let text = edited(&[
        Change::RouteVoice {
            route: "speak".to_owned(),
            voice: Some("tara".to_owned()),
        },
        Change::RouteLanguage {
            route: "speak".to_owned(),
            language: Some("en".to_owned()),
        },
    ]);
    let config = load(&text, "config.toml").unwrap();
    assert_eq!(
        config.chains["speak"].default_voice.as_deref(),
        Some("tara")
    );
    assert_eq!(
        config.chains["speak"].default_language.as_deref(),
        Some("en")
    );
    assert!(
        text.contains("default_voice = \"tara\"   # the house voice"),
        "{text}"
    );

    let cleared = apply(
        &text,
        &[Change::RouteLanguage {
            route: "speak".to_owned(),
            language: None,
        }],
    )
    .unwrap();
    assert!(!cleared.contains("default_language"), "{cleared}");
}

#[test]
fn the_language_switches_make_their_section() {
    let text = edited(&[
        Change::Language {
            switch: LanguageSwitch::Detect,
            on: false,
        },
        Change::Language {
            switch: LanguageSwitch::Enforce,
            on: false,
        },
    ]);

    assert!(
        text.contains("[language]\ndetect = false\nenforce = false\n"),
        "{text}"
    );
    let config = load(&text, "config.toml").unwrap();
    assert!(!config.language.detect);
    assert!(!config.language.enforce);
}

#[test]
fn a_display_name_for_no_alias_does_not_load() {
    let text = format!("{FILE}\n[voices.display_names]\nnobody = \"Nobody\"\n");
    let errors = load(&text, "config.toml").unwrap_err();

    assert!(
        errors
            .errors()
            .iter()
            .any(|error| error.kind.code() == "unknown_alias"),
        "{errors}"
    );
}

#[test]
fn the_rupee_rate_is_written_in_usage_and_removed_again() {
    let text = edited(&[Change::UsageRate {
        hundredths: Some(8_050),
    }]);

    assert!(text.contains("[usage]\ninr_per_usd = 80.5\n"), "{text}");
    let config = load(&text, "config.toml").unwrap();
    assert!((config.usage.inr_per_usd - 80.5).abs() < f64::EPSILON);

    let removed = apply(&text, &[Change::UsageRate { hundredths: None }]).unwrap();
    assert!(!removed.contains("inr_per_usd"), "{removed}");
    let config = load(&removed, "config.toml").unwrap();
    assert!((config.usage.inr_per_usd - DEFAULT_INR_PER_USD).abs() < f64::EPSILON);
    let untouched = apply(FILE, &[Change::UsageRate { hundredths: None }]).unwrap();
    assert_eq!(untouched, FILE);
}
