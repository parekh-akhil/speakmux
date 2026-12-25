//! `[local]`: where the speech models of this computer are.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use speakmux_core::config::{ConfigErrorKind, LocalConfig, load};

#[test]
fn the_models_are_next_to_the_file_unless_it_says_otherwise() {
    let config = load("", "c.toml").unwrap();
    assert_eq!(config.local, LocalConfig::default());
    assert_eq!(config.local.models_dir, Path::new("models"));

    let config = load("[local]\nmodels_dir = \"D:/speech\"\n", "c.toml").unwrap();
    assert_eq!(config.local.models_dir, Path::new("D:/speech"));
    assert_eq!(
        config.local.fields(),
        [("models_dir", "\"D:/speech\"".to_owned())]
    );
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
