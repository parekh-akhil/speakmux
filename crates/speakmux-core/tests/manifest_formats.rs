//! A manifest names formats only from the one table of format names.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::manifest::{Rule, parse, validate};

const VALID: &str = include_str!("fixtures/valid.toml");
const UNKNOWN: &str = include_str!("fixtures/unknown_format.toml");

#[test]
fn every_name_of_the_table_is_accepted() {
    let names = [
        "wav", "mp3", "mpeg", "mpga", "m4a", "mp4", "flac", "ogg", "opus", "webm", "pcm",
    ];
    let mut manifest = parse(VALID).unwrap();
    manifest.models[0].input_formats = names.map(str::to_owned).to_vec();
    manifest.models[1].output_formats = names.map(str::to_owned).to_vec();

    assert_eq!(validate(&manifest), Vec::new());
}

#[test]
fn a_name_outside_the_table_is_a_violation_of_its_list() {
    let manifest = parse(UNKNOWN).unwrap();

    let violations = validate(&manifest);

    let found: Vec<_> = violations
        .iter()
        .map(|violation| (violation.rule, violation.key.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (Rule::UnknownFormat, "models.example-1.input_formats"),
            (Rule::UnknownFormat, "models.example-1.input_formats"),
            (Rule::UnknownFormat, "models.example-voice-1.output_formats"),
        ]
    );
    assert!(violations[0].message.contains("\"aac\""), "{violations:?}");
    assert!(violations[1].message.contains("\"MP3\""), "{violations:?}");
    assert!(
        violations[2].message.contains("\"mulaw\""),
        "{violations:?}"
    );
    assert!(violations[0].message.contains("mpga"), "{violations:?}");
}
