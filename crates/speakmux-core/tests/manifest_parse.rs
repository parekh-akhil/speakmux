//! Parsing of provider manifests into typed values.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::manifest::{Auth, Date, Group, ManifestError, PriceUnit, Status, parse};

const FULL: &str = include_str!("fixtures/full.toml");

#[test]
fn parses_full_manifest() {
    let manifest = parse(FULL).unwrap();

    assert_eq!(manifest.schema, 1);
    assert_eq!(manifest.id, "example");
    assert_eq!(manifest.auth, Auth::HeaderKey);
    assert_eq!(manifest.tracking_issue, Some(12));

    let stt = manifest.stt.as_ref().unwrap();
    let sync = &stt.capabilities["sync"];
    assert_eq!(sync.status, Status::Done);
    assert_eq!(sync.live_verified, Some(Date::constant(2026, 12, 20)));
    assert_eq!(
        stt.capabilities["language_hint"].note.as_deref(),
        Some("after milestone 5")
    );
    assert!(manifest.tts.is_none());
    assert_eq!(
        manifest.common.capabilities["error_mapping"].status,
        Status::Partial
    );

    let model = &manifest.models[0];
    assert_eq!(model.group, Group::Free);
    assert_eq!(model.languages, ["en", "hi", "gu"]);
    assert_eq!(model.max_clip_seconds, Some(30));
    let price = model.price.as_ref().unwrap();
    assert_eq!(price.unit, PriceUnit::UsdPerAudioHour);
    assert_eq!(price.as_of, Date::constant(2026, 12, 10));
}

#[test]
fn rejects_unknown_status() {
    let text = FULL.replace("status = \"done\"", "status = \"finished\"");
    match parse(&text) {
        Err(ManifestError::Toml { message, .. }) => assert!(message.contains("finished")),
        other => panic!("expected Toml error, got {other:?}"),
    }
}

#[test]
fn rejects_unknown_top_level_key() {
    let text = format!("surprise = true\n{FULL}");
    match parse(&text) {
        Err(ManifestError::Toml { message, .. }) => assert!(message.contains("surprise")),
        other => panic!("expected Toml error, got {other:?}"),
    }
}

#[test]
fn empty_input_is_empty_error() {
    assert!(matches!(parse(""), Err(ManifestError::Empty)));
    assert!(matches!(parse("  \n\t\n"), Err(ManifestError::Empty)));
}

#[test]
fn syntax_error_reports_line() {
    match parse("schema = 1\nid = \n") {
        Err(ManifestError::Toml { line, .. }) => assert_eq!(line, Some(2)),
        other => panic!("expected Toml error, got {other:?}"),
    }
}

#[test]
fn missing_required_key_names_the_key() {
    let text = FULL.replace("name = \"Example Speech\"\n", "");
    assert_ne!(text, FULL);
    match parse(&text) {
        Err(ManifestError::Toml { message, .. }) => assert!(message.contains("name"), "{message}"),
        other => panic!("expected Toml error, got {other:?}"),
    }
}
