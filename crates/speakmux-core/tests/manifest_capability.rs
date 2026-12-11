//! Evidence kinds per capability and effective status per model.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::manifest::{
    COMMON_CAPABILITIES, Capability, Evidence, Kind, Manifest, STT_CAPABILITIES, Section,
    SectionName, Status, TTS_CAPABILITIES, effective_status, evidence, parse,
};

const VALID: &str = include_str!("fixtures/valid.toml");

fn valid() -> Manifest {
    parse(VALID).unwrap()
}

#[test]
fn every_stt_and_tts_capability_needs_a_test() {
    for key in STT_CAPABILITIES {
        assert_eq!(
            evidence(SectionName::Stt, key),
            Some(Evidence::Test),
            "{key}"
        );
    }
    for key in TTS_CAPABILITIES {
        assert_eq!(
            evidence(SectionName::Tts, key),
            Some(Evidence::Test),
            "{key}"
        );
    }
}

#[test]
fn common_capabilities_by_evidence() {
    for key in COMMON_CAPABILITIES {
        let expected = match *key {
            "recorded_tests" => Evidence::Recordings,
            "live_test" => Evidence::LiveTest,
            "docs_page" => Evidence::Page,
            _ => Evidence::Test,
        };
        assert_eq!(evidence(SectionName::Common, key), Some(expected), "{key}");
    }
}

#[test]
fn evidence_is_none_for_a_key_not_valid_in_the_section() {
    assert_eq!(evidence(SectionName::Stt, "synthesis"), None);
    assert_eq!(evidence(SectionName::Tts, "sync"), None);
    assert_eq!(evidence(SectionName::Common, "sync"), None);
    assert_eq!(evidence(SectionName::Stt, "docs_page"), None);
    assert_eq!(evidence(SectionName::Stt, "telepathy"), None);
}

fn override_status(manifest: &mut Manifest, model: usize, key: &str, status: Status) {
    manifest.models[model].capabilities.insert(
        key.to_owned(),
        Capability {
            status,
            note: Some("note".to_owned()),
            live_verified: None,
        },
    );
}

#[test]
fn effective_status_is_the_provider_status_without_an_override() {
    let manifest = valid();

    assert_eq!(
        effective_status(&manifest, &manifest.models[0], "word_timestamps"),
        Some(Status::Partial)
    );
    assert_eq!(
        effective_status(&manifest, &manifest.models[1], "format_mp3"),
        Some(Status::Done)
    );
}

#[test]
fn effective_status_is_the_override_when_present() {
    let mut manifest = valid();
    override_status(&mut manifest, 0, "word_timestamps", Status::Unsupported);

    assert_eq!(
        effective_status(&manifest, &manifest.models[0], "word_timestamps"),
        Some(Status::Unsupported)
    );
    assert_eq!(
        effective_status(&manifest, &manifest.models[0], "sync"),
        Some(Status::Done)
    );
}

#[test]
fn effective_status_is_none_for_a_key_the_section_does_not_state() {
    let manifest = valid();

    assert_eq!(
        effective_status(&manifest, &manifest.models[0], "synthesis"),
        None
    );
}

#[test]
fn effective_status_is_none_when_the_kind_section_is_absent() {
    let mut manifest = valid();
    manifest.stt = None;

    assert_eq!(manifest.models[0].kind, Kind::Stt);
    assert_eq!(
        effective_status(&manifest, &manifest.models[0], "sync"),
        None
    );
}

#[test]
fn effective_status_is_none_when_the_kind_section_has_a_reason() {
    let mut manifest = valid();
    override_status(&mut manifest, 1, "speed", Status::Unsupported);
    manifest.tts = Some(Section {
        capabilities: std::collections::BTreeMap::new(),
        unsupported_reason: Some("No text-to-speech.".to_owned()),
    });

    assert_eq!(
        effective_status(&manifest, &manifest.models[1], "speed"),
        None
    );
}
