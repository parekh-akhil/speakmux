//! `[local]`: where the speech models of this computer are.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use speakmux_core::config::{ConfigErrorKind, LocalConfig, load};

#[test]
fn the_models_are_next_to_the_file_unless_it_says_otherwise() {
    let config = load("", "c.toml").unwrap();
    assert_eq!(config.local, LocalConfig::default());
    assert_eq!(config.local.models_dir, Path::new("models"));

    let text = "[local]\nmodels_dir = \"D:/speech\"\nthreads = 6\nkeep_loaded_minutes = 0\n";
    let config = load(text, "c.toml").unwrap();
    assert_eq!(config.local.models_dir, Path::new("D:/speech"));
    assert_eq!(config.local.keep_loaded(), Duration::ZERO);
    assert_eq!(
        config.local.fields(),
        [
            ("models_dir", "\"D:/speech\"".to_owned()),
            ("threads", "6".to_owned()),
            ("keep_loaded_minutes", "0".to_owned()),
        ]
    );
}

#[test]
fn a_model_leaves_the_computer_room_unless_the_file_says_otherwise() {
    let local = LocalConfig::default();
    assert_eq!(local.threads, 0);
    assert!((1..=4).contains(&local.threads_used()));
    let config = load("[local]\nthreads = 12\n", "c.toml").unwrap();
    assert_eq!(config.local.threads_used(), 12);
    assert_eq!(local.keep_loaded(), Duration::from_secs(600));
}

/// A provider on this computer has no key and no address. What it would do
/// with one is nothing, so one is refused.
#[test]
fn a_provider_on_this_computer_needs_nothing_and_takes_no_key() {
    let config = load(
        "[providers.local]\n[providers.here]\nkind = \"local\"\nstt_models = [\"whisper-base\"]\n",
        "c.toml",
    )
    .unwrap();
    for name in ["local", "here"] {
        let entry = &config.providers[name];
        assert!(entry.is_local() && entry.credentials.is_empty(), "{name}");
        assert_eq!(config.key_place(&config, name, 0), Some(0), "{name}");
    }
    let nothing_set = BTreeMap::<String, String>::new();
    let problems = config.serving_problems("", "c.toml", &nothing_set);
    assert!(
        problems
            .iter()
            .all(|problem| problem.kind == ConfigErrorKind::NoKeys)
    );

    for (field, value) in [
        ("base_url", "\"http://127.0.0.1:1\""),
        ("credentials", "[\"env:KEY\"]"),
        ("strategy", "\"latency\""),
        ("passthrough", "\"speech\""),
        ("proxy", "\"direct\""),
        ("key_proxies", "{ \"env:KEY\" = \"direct\" }"),
    ] {
        let errors = load(&format!("[providers.local]\n{field} = {value}\n"), "c.toml");
        let errors = errors.unwrap_err();
        assert!(
            errors.errors().iter().any(|error| {
                error.kind == ConfigErrorKind::NotForLocal
                    && error.message.contains(&format!("`{field}`"))
            }),
            "{errors}"
        );
    }
}

#[test]
fn a_folder_that_is_none_and_an_unknown_key_are_refused() {
    for (text, kind) in [
        ("[local]\nmodels_dir = \"\"\n", ConfigErrorKind::InvalidPath),
        (
            "[local]\nmodels_dir = \"a\\nb\"\n",
            ConfigErrorKind::InvalidPath,
        ),
        ("[local]\nfolder = \"a\"\n", ConfigErrorKind::UnknownKey),
        ("[local]\nthreads = 257\n", ConfigErrorKind::OutOfRange),
        (
            "[local]\nkeep_loaded_minutes = 1441\n",
            ConfigErrorKind::OutOfRange,
        ),
    ] {
        let errors = load(text, "c.toml").unwrap_err();
        let found: Vec<_> = errors.errors().iter().map(|error| error.kind).collect();
        assert_eq!(found, [kind], "{text}");
    }
    let errors = load("[local]\nmodels_dir = \"\"\n", "c.toml").unwrap_err();
    assert!(
        errors.to_string().contains("`models_dir` of `[local]`"),
        "{errors}"
    );
}
