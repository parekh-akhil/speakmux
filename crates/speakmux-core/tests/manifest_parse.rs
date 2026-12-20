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
    let tts = manifest.tts.as_ref().unwrap();
    assert_eq!(
        tts.unsupported_reason.as_deref(),
        Some("The free tier has no text-to-speech.")
    );
    assert!(tts.capabilities.is_empty());
    assert!(stt.unsupported_reason.is_none());
    assert_eq!(
        manifest.common.capabilities["error_mapping"].status,
        Status::Partial
    );

    let model = &manifest.models[0];
    assert_eq!(model.group, Group::Free);
    assert_eq!(model.languages, ["en", "hi", "gu"]);
    assert_eq!(model.max_clip_seconds, Some(30));
    assert_eq!(model.live_verified, Some(Date::constant(2026, 12, 20)));
    let word_timestamps = &model.capabilities["word_timestamps"];
    assert_eq!(word_timestamps.status, Status::Unsupported);
    assert_eq!(
        word_timestamps.note.as_deref(),
        Some("This model returns text only.")
    );
    let price = model.price.as_ref().unwrap();
    assert_eq!(price.unit, PriceUnit::UsdPerAudioHour);
    assert_eq!(price.as_of, Date::constant(2026, 12, 10));
    assert_eq!(price.source, "https://example.com/pricing");
}

#[test]
fn every_auth_form_is_read_from_its_written_name() {
    for (written, auth) in [
        ("none", Auth::None),
        ("bearer", Auth::Bearer),
        ("header-key", Auth::HeaderKey),
        ("token", Auth::Token),
        ("basic", Auth::Basic),
        ("signed", Auth::Signed),
        ("token-exchange", Auth::TokenExchange),
    ] {
        let text = FULL.replace("auth = \"header-key\"", &format!("auth = \"{written}\""));

        let manifest = parse(&text).unwrap();

        assert_eq!(manifest.auth, auth, "{written}");
    }
}

#[test]
fn rejects_an_auth_form_written_another_way() {
    for written in ["Token", "TOKEN", "header_key", "api-key"] {
        let text = FULL.replace("auth = \"header-key\"", &format!("auth = \"{written}\""));
        match parse(&text) {
            Err(ManifestError::Toml { message, .. }) => assert!(message.contains(written)),
            other => panic!("expected Toml error for {written}, got {other:?}"),
        }
    }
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

#[test]
fn model_without_overrides_or_date_parses_with_defaults() {
    let manifest = parse(include_str!("fixtures/valid.toml")).unwrap();

    let model = &manifest.models[0];
    assert!(model.capabilities.is_empty());
    assert_eq!(model.live_verified, None);
}

#[test]
fn rejects_unknown_key_in_a_model_override() {
    let text = FULL.replace("note = \"This model", "surprise = 1\nnote = \"This model");
    assert_ne!(text, FULL);
    match parse(&text) {
        Err(ManifestError::Toml { message, .. }) => assert!(message.contains("surprise")),
        other => panic!("expected Toml error, got {other:?}"),
    }
}

#[test]
fn a_price_gives_the_cost_of_audio_hours_or_million_characters_in_dollars() {
    let price = |amount, unit| speakmux_core::manifest::Price {
        amount,
        unit,
        as_of: Date::constant(2026, 12, 10),
        source: "https://example.com/pricing".to_owned(),
    };
    let hourly = price(0.04, PriceUnit::UsdPerAudioHour);
    let per_million = price(22.0, PriceUnit::UsdPerMillionChars);

    let half_hour = hourly.usd(Some(1_800.0), None).unwrap();
    assert!((half_hour - 0.02).abs() < 1e-12);
    assert_eq!(hourly.usd(None, Some(100)), None, "no audio length");
    let thousand = per_million.usd(None, Some(1_000)).unwrap();
    assert!((thousand - 0.022).abs() < 1e-12);
    assert_eq!(per_million.usd(Some(9.0), None), None, "no characters");
    assert_eq!(
        price(10.0, PriceUnit::InrPerAudioHour).usd(Some(3_600.0), None),
        None,
        "not converted from rupees"
    );
}
