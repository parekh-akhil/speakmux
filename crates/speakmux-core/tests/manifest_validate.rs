//! Semantic validation rules for provider manifests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::manifest::{
    Capability, Date, Kind, Manifest, PriceChange, PriceUnit, Rule, Section, Status, TokenRates,
    Violation, parse, validate,
};

const VALID: &str = include_str!("fixtures/valid.toml");

fn valid() -> Manifest {
    parse(VALID).unwrap()
}

fn capability(status: Status, note: Option<&str>, verified: Option<Date>) -> Capability {
    Capability {
        status,
        note: note.map(str::to_owned),
        live_verified: verified,
    }
}

fn set_stt(manifest: &mut Manifest, key: &str, value: Capability) {
    manifest
        .stt
        .as_mut()
        .unwrap()
        .capabilities
        .insert(key.to_owned(), value);
}

fn assert_single(violations: &[Violation], rule: Rule, key: &str) {
    assert_eq!(
        violations.len(),
        1,
        "expected one violation: {violations:?}"
    );
    assert_eq!(violations[0].rule, rule);
    assert_eq!(violations[0].key, key);
    assert!(!violations[0].message.is_empty());
}

#[test]
fn valid_manifest_has_no_violations() {
    assert_eq!(validate(&valid()), Vec::new());
}

#[test]
fn schema_version() {
    let mut manifest = valid();
    manifest.schema = 2;

    assert_single(&validate(&manifest), Rule::SchemaVersion, "schema");
}

#[test]
fn invalid_id() {
    for bad in [
        "",
        "-",
        "my-provider",
        "1provider",
        "_provider",
        "Example",
        "my provider",
        "caf\u{e9}",
    ] {
        let mut manifest = valid();
        bad.clone_into(&mut manifest.id);

        assert_single(&validate(&manifest), Rule::InvalidId, "id");
    }
}

#[test]
fn snake_case_ids_are_valid() {
    for good in ["openai_compatible", "a", "groq2", "x_1_y"] {
        let mut manifest = valid();
        good.clone_into(&mut manifest.id);

        assert_eq!(validate(&manifest), Vec::new(), "{good}");
    }
}

#[test]
fn missing_tts_section() {
    let mut manifest = valid();
    manifest.tts = None;
    manifest.models.retain(|model| model.kind != Kind::Tts);

    assert_single(&validate(&manifest), Rule::MissingSection, "tts");
}

#[test]
fn missing_stt_section() {
    let mut manifest = valid();
    manifest.stt = None;
    manifest.models.retain(|model| model.kind != Kind::Stt);

    assert_single(&validate(&manifest), Rule::MissingSection, "stt");
}

#[test]
fn missing_both_sections() {
    let mut manifest = valid();
    manifest.stt = None;
    manifest.tts = None;
    manifest.models.clear();

    let violations = validate(&manifest);

    let found: Vec<(Rule, &str)> = violations
        .iter()
        .map(|violation| (violation.rule, violation.key.as_str()))
        .collect();
    assert_eq!(
        found,
        [(Rule::MissingSection, "stt"), (Rule::MissingSection, "tts")]
    );
}

fn reason_section(reason: &str) -> Section {
    Section {
        capabilities: BTreeMap::new(),
        unsupported_reason: Some(reason.to_owned()),
    }
}

#[test]
fn reason_section_is_exempt_from_missing_capability_and_section_without_model() {
    for kind in [Kind::Stt, Kind::Tts] {
        let mut manifest = valid();
        match kind {
            Kind::Stt => manifest.stt = Some(reason_section("No speech-to-text.")),
            Kind::Tts => manifest.tts = Some(reason_section("No text-to-speech.")),
        }
        manifest.models.retain(|model| model.kind != kind);

        assert_eq!(validate(&manifest), Vec::new(), "{kind:?}");
    }
}

#[test]
fn reason_with_capability() {
    let mut manifest = valid();
    let mut section = reason_section("No text-to-speech.");
    section.capabilities.insert(
        "synthesis".to_owned(),
        capability(Status::Done, None, Some(Date::constant(2026, 12, 20))),
    );
    manifest.tts = Some(section);
    manifest.models.retain(|model| model.kind != Kind::Tts);

    assert_single(&validate(&manifest), Rule::ReasonWithContent, "tts");
}

#[test]
fn reason_with_model() {
    let mut manifest = valid();
    manifest.tts = Some(reason_section("No text-to-speech."));

    assert_single(
        &validate(&manifest),
        Rule::ReasonWithContent,
        "models.example-voice-1",
    );
}

#[test]
fn empty_reason_is_no_reason() {
    for blank in ["", "  \t"] {
        let mut manifest = valid();
        manifest.tts = Some(reason_section(blank));
        manifest.models.retain(|model| model.kind != Kind::Tts);

        assert_single(
            &validate(&manifest),
            Rule::ReasonWithContent,
            "tts.unsupported_reason",
        );
    }
}

fn override_on_first_model(manifest: &mut Manifest, key: &str, value: Capability) {
    manifest.models[0]
        .capabilities
        .insert(key.to_owned(), value);
}

#[test]
fn model_override_is_valid_when_lower_and_noted() {
    for status in [Status::Partial, Status::Planned, Status::Unsupported] {
        let mut manifest = valid();
        override_on_first_model(
            &mut manifest,
            "word_timestamps",
            capability(status, Some("This model returns text only."), None),
        );

        assert_eq!(validate(&manifest), Vec::new(), "{status:?}");
    }
}

#[test]
fn model_override_unknown() {
    for key in ["telepathy", "synthesis", "docs_page"] {
        let mut manifest = valid();
        override_on_first_model(
            &mut manifest,
            key,
            capability(Status::Unsupported, Some("why"), None),
        );

        assert_single(
            &validate(&manifest),
            Rule::ModelOverrideUnknown,
            &format!("models.example-1.capabilities.{key}"),
        );
    }
}

#[test]
fn model_override_known_for_tts_kind() {
    let mut manifest = valid();
    manifest.models[1].capabilities.insert(
        "speed".to_owned(),
        capability(Status::Unsupported, Some("fixed speed"), None),
    );
    assert_eq!(validate(&manifest), Vec::new());

    manifest.models[1].capabilities.insert(
        "sync".to_owned(),
        capability(Status::Unsupported, Some("wrong kind"), None),
    );
    assert_single(
        &validate(&manifest),
        Rule::ModelOverrideUnknown,
        "models.example-voice-1.capabilities.sync",
    );
}

#[test]
fn model_override_done() {
    let mut manifest = valid();
    override_on_first_model(
        &mut manifest,
        "word_timestamps",
        capability(Status::Done, Some("n"), None),
    );

    assert_single(
        &validate(&manifest),
        Rule::ModelOverrideDone,
        "models.example-1.capabilities.word_timestamps",
    );
}

#[test]
fn model_override_note_required() {
    for status in [Status::Partial, Status::Planned, Status::Unsupported] {
        for note in [None, Some(""), Some("  \t")] {
            let mut manifest = valid();
            override_on_first_model(
                &mut manifest,
                "word_timestamps",
                capability(status, note, None),
            );

            assert_single(
                &validate(&manifest),
                Rule::ModelOverrideNoteRequired,
                "models.example-1.capabilities.word_timestamps",
            );
        }
    }
}

#[test]
fn live_verified_required_for_test_and_live_test_evidence_in_common() {
    for key in ["multi_credential", "live_test"] {
        let mut manifest = valid();
        manifest
            .common
            .capabilities
            .insert(key.to_owned(), capability(Status::Done, None, None));

        assert_single(
            &validate(&manifest),
            Rule::LiveVerifiedRequired,
            &format!("common.capabilities.{key}"),
        );
    }
}

#[test]
fn live_verified_not_required_for_recordings_and_page_evidence() {
    for key in ["recorded_tests", "docs_page"] {
        let mut manifest = valid();
        manifest
            .common
            .capabilities
            .insert(key.to_owned(), capability(Status::Done, None, None));

        assert_eq!(validate(&manifest), Vec::new(), "{key}");
    }
}

#[test]
fn unknown_capability() {
    let mut manifest = valid();
    set_stt(
        &mut manifest,
        "telepathy",
        capability(Status::Unsupported, Some("not a thing"), None),
    );

    assert_single(
        &validate(&manifest),
        Rule::UnknownCapability,
        "stt.capabilities.telepathy",
    );
}

#[test]
fn missing_capability() {
    let mut manifest = valid();
    manifest
        .tts
        .as_mut()
        .unwrap()
        .capabilities
        .remove("speed")
        .unwrap();

    assert_single(
        &validate(&manifest),
        Rule::MissingCapability,
        "tts.capabilities.speed",
    );
}

#[test]
fn missing_capability_in_common() {
    let mut manifest = valid();
    manifest.common.capabilities.remove("docs_page").unwrap();

    assert_single(
        &validate(&manifest),
        Rule::MissingCapability,
        "common.capabilities.docs_page",
    );
}

#[test]
fn note_required() {
    for status in [Status::Partial, Status::Planned, Status::Unsupported] {
        for note in [None, Some(""), Some("  \t")] {
            let mut manifest = valid();
            set_stt(&mut manifest, "sync", capability(status, note, None));

            assert_single(
                &validate(&manifest),
                Rule::NoteRequired,
                "stt.capabilities.sync",
            );
        }
    }
}

#[test]
fn note_not_required_for_done() {
    let mut manifest = valid();
    set_stt(
        &mut manifest,
        "sync",
        capability(Status::Done, None, Some(Date::constant(2026, 12, 20))),
    );

    assert_eq!(validate(&manifest), Vec::new());
}

#[test]
fn live_verified_required() {
    let mut manifest = valid();
    set_stt(&mut manifest, "sync", capability(Status::Done, None, None));

    assert_single(
        &validate(&manifest),
        Rule::LiveVerifiedRequired,
        "stt.capabilities.sync",
    );
}

#[test]
fn live_verified_not_allowed() {
    for status in [Status::Planned, Status::Unsupported] {
        let mut manifest = valid();
        set_stt(
            &mut manifest,
            "sync",
            capability(status, Some("why"), Some(Date::constant(2026, 12, 20))),
        );

        assert_single(
            &validate(&manifest),
            Rule::LiveVerifiedNotAllowed,
            "stt.capabilities.sync",
        );
    }
}

#[test]
fn live_verified_allowed_for_partial() {
    let mut manifest = valid();
    set_stt(
        &mut manifest,
        "sync",
        capability(
            Status::Partial,
            Some("gaps"),
            Some(Date::constant(2026, 12, 20)),
        ),
    );

    assert_eq!(validate(&manifest), Vec::new());
}

fn assert_rules(violations: &[Violation], expected: &[(Rule, &str)]) {
    let found: Vec<(Rule, &str)> = violations
        .iter()
        .map(|violation| (violation.rule, violation.key.as_str()))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn model_kind_without_section() {
    let mut manifest = valid();
    manifest.stt = None;

    assert_rules(
        &validate(&manifest),
        &[
            (Rule::MissingSection, "stt"),
            (Rule::ModelKindWithoutSection, "models.example-1"),
        ],
    );
}

#[test]
fn model_kind_without_tts_section() {
    let mut manifest = valid();
    manifest.tts = None;

    assert_rules(
        &validate(&manifest),
        &[
            (Rule::MissingSection, "tts"),
            (Rule::ModelKindWithoutSection, "models.example-voice-1"),
        ],
    );
}

#[test]
fn duplicate_model() {
    let mut manifest = valid();
    let copy = manifest.models[0].clone();
    manifest.models.push(copy);

    assert_single(
        &validate(&manifest),
        Rule::DuplicateModel,
        "models.example-1",
    );
}

#[test]
fn same_id_with_different_kind_is_not_duplicate() {
    let mut manifest = valid();
    let mut tts = manifest.models[1].clone();
    "example-1".clone_into(&mut tts.id);
    manifest.models.push(tts);

    assert_eq!(validate(&manifest), Vec::new());
}

#[test]
fn price_unit_mismatch() {
    let mut manifest = valid();
    manifest.models[0].price.as_mut().unwrap().unit = PriceUnit::InrPerMillionChars;

    assert_single(
        &validate(&manifest),
        Rule::PriceUnitMismatch,
        "models.example-1",
    );
}

#[test]
fn price_unit_mismatch_for_tts() {
    let mut manifest = valid();
    manifest.models[1].price.as_mut().unwrap().unit = PriceUnit::UsdPerAudioHour;

    assert_single(
        &validate(&manifest),
        Rule::PriceUnitMismatch,
        "models.example-voice-1",
    );
}

#[test]
fn reports_all_violations_not_just_first() {
    let mut manifest = valid();
    manifest.schema = 9;
    "Bad Id".clone_into(&mut manifest.id);
    manifest.models[0].kind = Kind::Tts;

    let violations = validate(&manifest);

    let rules: Vec<Rule> = violations.iter().map(|violation| violation.rule).collect();
    assert_eq!(
        rules,
        [
            Rule::SchemaVersion,
            Rule::InvalidId,
            Rule::SectionWithoutModel,
            Rule::PriceUnitMismatch
        ]
    );
}

#[test]
fn section_without_model() {
    let mut manifest = valid();
    manifest.models.retain(|model| model.kind != Kind::Stt);

    assert_single(&validate(&manifest), Rule::SectionWithoutModel, "stt");
}

#[test]
fn tts_section_without_model() {
    let mut manifest = valid();
    manifest.models.retain(|model| model.kind != Kind::Tts);

    assert_single(&validate(&manifest), Rule::SectionWithoutModel, "tts");
}

#[test]
fn invalid_price() {
    for amount in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01] {
        let mut manifest = valid();
        manifest.models[0].price.as_mut().unwrap().amount = amount;

        assert_single(
            &validate(&manifest),
            Rule::InvalidPrice,
            "models.example-1.price.amount",
        );
    }
}

#[test]
fn a_price_without_an_https_source_is_invalid() {
    for source in [
        "",
        "https://",
        "http://example.com/pricing",
        "the pricing page",
        "https://a b",
    ] {
        let mut manifest = valid();
        source.clone_into(&mut manifest.models[0].price.as_mut().unwrap().source);

        assert_single(
            &validate(&manifest),
            Rule::InvalidPrice,
            "models.example-1.price.source",
        );
    }
}

#[test]
fn zero_price_is_valid() {
    let mut manifest = valid();
    manifest.models[0].price.as_mut().unwrap().amount = 0.0;

    assert_eq!(validate(&manifest), Vec::new());
}

#[test]
fn a_price_per_token_needs_rates_and_no_amount() {
    let mut manifest = valid();
    let price = manifest.models[0].price.as_mut().unwrap();
    price.unit = PriceUnit::UsdPerMillionTokens;
    price.amount = 0.0;
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-1.price.tokens",
    );

    let price = manifest.models[0].price.as_mut().unwrap();
    price.tokens = Some(TokenRates {
        audio_in: Some(2.0),
        text_out: Some(12.0),
        ..TokenRates::default()
    });
    assert_eq!(validate(&manifest), Vec::new());

    manifest.models[0].price.as_mut().unwrap().amount = 1.0;
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-1.price.amount",
    );

    let price = manifest.models[0].price.as_mut().unwrap();
    price.amount = 0.0;
    price.tokens = Some(TokenRates {
        text_out: Some(-1.0),
        ..TokenRates::default()
    });
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-1.price.tokens.text_out",
    );

    manifest.models[0].price.as_mut().unwrap().tokens = Some(TokenRates::default());
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-1.price.tokens",
    );
}

#[test]
fn rates_go_only_with_a_price_per_token() {
    let mut manifest = valid();
    manifest.models[0].price.as_mut().unwrap().tokens = Some(TokenRates {
        audio_in: Some(2.0),
        ..TokenRates::default()
    });
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-1.price.tokens",
    );
}

#[test]
fn a_least_length_and_a_prompt_addon_go_only_per_audio_hour() {
    let mut manifest = valid();
    let price = manifest.models[0].price.as_mut().unwrap();
    price.min_billed_seconds = Some(10);
    price.prompt_addon = Some(0.078);
    assert_eq!(validate(&manifest), Vec::new());

    manifest.models[0]
        .price
        .as_mut()
        .unwrap()
        .min_billed_seconds = Some(0);
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-1.price.min_billed_seconds",
    );

    let mut manifest = valid();
    manifest.models[1].price.as_mut().unwrap().prompt_addon = Some(1.0);
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-voice-1.price.prompt_addon",
    );
}

#[test]
fn price_changes_need_a_price_and_different_days() {
    let mut manifest = valid();
    let later = PriceChange {
        from: Date::constant(2027, 1, 1),
        price: manifest.models[0].price.clone().unwrap(),
    };
    manifest.models[0].price_changes = vec![later.clone()];
    assert_eq!(validate(&manifest), Vec::new());

    manifest.models[0].price_changes = vec![later.clone(), later.clone()];
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-1.price_changes[1].from",
    );

    manifest.models[0].price_changes = vec![later];
    manifest.models[0].price = None;
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-1.price_changes",
    );
}

#[test]
fn a_live_price_is_that_of_a_model_that_transcribes() {
    let price = valid().models[0].price.clone();
    let mut manifest = valid();
    manifest.models[0].live_price = price.clone();
    manifest.models[0].live_price_any_language = price.clone();
    assert_eq!(validate(&manifest), Vec::new());
    let day = Date::constant(2027, 1, 1);
    let mut dearer = price.clone().unwrap();
    dearer.amount += 1.0;
    manifest.models[0].live_price_any_language = Some(dearer.clone());
    let model = &manifest.models[0];
    assert_eq!(model.live_price_on(day, true), price.as_ref());
    assert_eq!(model.live_price_on(day, false), Some(&dearer));

    manifest.models[0].live_price = None;
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-1.live_price_any_language",
    );
    manifest.models[0].live_price_any_language = None;
    let model = &manifest.models[0];
    assert_eq!(model.live_price_on(day, false), price.as_ref(), "a clip's");

    let voice = manifest
        .models
        .iter_mut()
        .find(|model| model.kind == Kind::Tts);
    let voice = voice.unwrap();
    voice.live_price = voice.price.clone();
    assert_single(
        &validate(&manifest),
        Rule::InvalidPrice,
        "models.example-voice-1.live_price",
    );
}

#[test]
fn a_price_change_is_checked_as_a_price() {
    let mut manifest = valid();
    let mut later = manifest.models[0].price.clone().unwrap();
    later.unit = PriceUnit::UsdPerMillionChars;
    manifest.models[0].price_changes = vec![PriceChange {
        from: Date::constant(2027, 1, 1),
        price: later,
    }];
    assert_single(
        &validate(&manifest),
        Rule::PriceUnitMismatch,
        "models.example-1.price_changes[0]",
    );
}

#[test]
fn empty_name() {
    for blank in ["", "  \t"] {
        let mut manifest = valid();
        blank.clone_into(&mut manifest.name);

        assert_single(&validate(&manifest), Rule::EmptyName, "name");
    }
}

#[test]
fn invalid_url() {
    for bad in [
        "",
        "example.com",
        "ftp://example.com",
        "javascript:alert(1)",
    ] {
        for key in ["homepage", "docs", "terms"] {
            let mut manifest = valid();
            let field = match key {
                "homepage" => &mut manifest.homepage,
                "docs" => &mut manifest.docs,
                _ => &mut manifest.terms,
            };
            bad.clone_into(field);

            assert_single(&validate(&manifest), Rule::InvalidUrl, key);
        }
    }
}

#[test]
fn http_url_is_valid() {
    let mut manifest = valid();
    "http://example.com".clone_into(&mut manifest.homepage);

    assert_eq!(validate(&manifest), Vec::new());
}

#[test]
fn invalid_tracking_issue() {
    let mut manifest = valid();
    manifest.tracking_issue = Some(0);

    assert_single(
        &validate(&manifest),
        Rule::InvalidTrackingIssue,
        "tracking_issue",
    );
}

#[test]
fn invalid_limit() {
    let mut manifest = valid();
    manifest.models[0].max_clip_seconds = Some(0);
    assert_single(
        &validate(&manifest),
        Rule::InvalidLimit,
        "models.example-1.max_clip_seconds",
    );

    let mut manifest = valid();
    manifest.models[0].max_bytes = Some(0);
    assert_single(
        &validate(&manifest),
        Rule::InvalidLimit,
        "models.example-1.max_bytes",
    );

    let mut manifest = valid();
    manifest.models[1].max_chars = Some(0);
    assert_single(
        &validate(&manifest),
        Rule::InvalidLimit,
        "models.example-voice-1.max_chars",
    );
}

#[test]
fn common_section_cannot_carry_a_reason() {
    let mut manifest = valid();
    manifest.common.unsupported_reason = Some("Nothing to state.".to_owned());

    assert_single(
        &validate(&manifest),
        Rule::ReasonWithContent,
        "common.unsupported_reason",
    );
}

#[test]
fn model_override_cannot_carry_a_live_verified_date() {
    let mut manifest = valid();
    override_on_first_model(
        &mut manifest,
        "word_timestamps",
        capability(
            Status::Unsupported,
            Some("This model returns text only."),
            Some(Date::constant(2026, 12, 20)),
        ),
    );

    assert_single(
        &validate(&manifest),
        Rule::LiveVerifiedNotAllowed,
        "models.example-1.capabilities.word_timestamps",
    );
}

#[test]
fn model_override_date_is_rejected_for_every_status() {
    for status in [Status::Partial, Status::Planned, Status::Unsupported] {
        let mut manifest = valid();
        override_on_first_model(
            &mut manifest,
            "word_timestamps",
            capability(status, Some("why"), Some(Date::constant(2026, 12, 20))),
        );

        assert_single(
            &validate(&manifest),
            Rule::LiveVerifiedNotAllowed,
            "models.example-1.capabilities.word_timestamps",
        );
    }
}
