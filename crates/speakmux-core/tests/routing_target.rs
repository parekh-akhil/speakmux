//! How a target is printed in messages and reports.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::TargetRef;
use speakmux_core::routing::target::{TargetId, expand};

fn target(provider: &str, credential: usize, model: &str) -> TargetId {
    TargetId {
        provider: provider.to_owned(),
        credential,
        model: model.to_owned(),
    }
}

#[test]
fn a_written_target_and_the_place_of_a_credential_name_a_target() {
    let written = TargetRef::parse("groq/canopylabs/orpheus-v1-english").unwrap();

    assert_eq!(
        TargetId::of(&written, 0),
        target("groq", 0, "canopylabs/orpheus-v1-english")
    );
    assert_eq!(
        TargetId::of(&written, 3),
        target("groq", 3, "canopylabs/orpheus-v1-english")
    );
}

#[test]
fn the_first_credential_prints_as_provider_and_model() {
    assert_eq!(
        target("groq", 0, "whisper-large-v3").to_string(),
        "groq/whisper-large-v3"
    );
    assert_eq!(
        target("groq", 0, "canopylabs/orpheus-v1-english").to_string(),
        "groq/canopylabs/orpheus-v1-english"
    );
}

#[test]
fn a_later_credential_adds_its_number_counted_from_one() {
    assert_eq!(target("groq", 1, "whisper").to_string(), "groq/whisper#2");
    assert_eq!(target("groq", 2, "whisper").to_string(), "groq/whisper#3");
    assert_eq!(target("local", 9, "a/b").to_string(), "local/a/b#10");
}

#[test]
fn the_largest_credential_number_does_not_overflow() {
    assert_eq!(
        target("groq", usize::MAX, "whisper").to_string(),
        format!("groq/whisper#{}", u128::try_from(usize::MAX).unwrap() + 1)
    );
}

#[test]
fn a_written_target_expands_to_one_target_for_each_credential() {
    let written = TargetRef::parse("groq/whisper").unwrap();

    assert_eq!(expand(&written, 0), []);
    assert_eq!(expand(&written, 1), [target("groq", 0, "whisper")]);
    let three: Vec<String> = expand(&written, 3)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(three, ["groq/whisper", "groq/whisper#2", "groq/whisper#3"]);
}
