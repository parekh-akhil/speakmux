//! Semantic rules a parsed manifest must satisfy.

use super::{
    COMMON_CAPABILITIES, Capability, Kind, Manifest, Model, PriceUnit, SCHEMA_VERSION,
    STT_CAPABILITIES, Section, Status, TTS_CAPABILITIES,
};

/// The rule a [`Violation`] breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// `schema` is not the version this crate reads.
    SchemaVersion,
    /// A section declares a capability name it does not define.
    UnknownCapability,
    /// A present section does not state a capability it defines.
    MissingCapability,
    /// A partial, planned or unsupported capability has no note.
    NoteRequired,
    /// A done capability has no `live_verified` date.
    LiveVerifiedRequired,
    /// A planned or unsupported capability has a `live_verified` date.
    LiveVerifiedNotAllowed,
    /// Neither `stt` nor `tts` is present.
    NoSpeechSection,
    /// A model's kind has no matching `stt` or `tts` section.
    ModelKindWithoutSection,
    /// Two models share an id and kind.
    DuplicateModel,
    /// A model is priced in a unit that does not fit its kind.
    PriceUnitMismatch,
    /// `id` is not a snake_case Rust identifier: it must start with a lowercase
    /// ASCII letter and contain only lowercase ASCII letters, digits and `_`.
    InvalidId,
    /// An `stt` or `tts` section is present but no model has that kind.
    SectionWithoutModel,
    /// A price amount is NaN, infinite or negative.
    InvalidPrice,
    /// `name` is empty or only whitespace.
    EmptyName,
    /// `homepage`, `docs` or `terms` does not start with `http://` or `https://`.
    InvalidUrl,
    /// `tracking_issue` is 0, which no GitHub issue has.
    InvalidTrackingIssue,
    /// A model's `max_clip_seconds`, `max_bytes` or `max_chars` is 0.
    InvalidLimit,
}

/// One broken rule, located by a dotted key path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The rule that was broken.
    pub rule: Rule,
    /// Dotted path to the offending item, such as `stt.capabilities.sync`.
    pub key: String,
    /// Human-readable explanation.
    pub message: String,
}

/// Checks `manifest` against every semantic rule and returns all violations.
///
/// Never stops at the first problem; an empty vector means the manifest is
/// valid.
#[must_use]
pub fn validate(manifest: &Manifest) -> Vec<Violation> {
    let mut violations = Vec::new();
    check_schema(manifest, &mut violations);
    check_id(manifest, &mut violations);
    check_identity(manifest, &mut violations);
    check_sections(manifest, &mut violations);
    check_section_models(manifest, &mut violations);
    check_models(manifest, &mut violations);
    violations
}

fn violation(rule: Rule, key: impl Into<String>, message: impl Into<String>) -> Violation {
    Violation {
        rule,
        key: key.into(),
        message: message.into(),
    }
}

fn check_schema(manifest: &Manifest, out: &mut Vec<Violation>) {
    if manifest.schema != SCHEMA_VERSION {
        out.push(violation(
            Rule::SchemaVersion,
            "schema",
            format!(
                "schema is {} but this version reads {SCHEMA_VERSION}",
                manifest.schema
            ),
        ));
    }
}

fn check_id(manifest: &Manifest, out: &mut Vec<Violation>) {
    if !is_snake_case_identifier(&manifest.id) {
        out.push(violation(
            Rule::InvalidId,
            "id",
            format!(
                "id {:?} must start with a lowercase ASCII letter and contain only lowercase \
                 ASCII letters, digits and '_', because it is also a Rust module name",
                manifest.id
            ),
        ));
    }
}

fn is_snake_case_identifier(id: &str) -> bool {
    let mut bytes = id.bytes();
    bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn check_identity(manifest: &Manifest, out: &mut Vec<Violation>) {
    if manifest.name.trim().is_empty() {
        out.push(violation(Rule::EmptyName, "name", "name must not be blank"));
    }
    let urls = [
        ("homepage", &manifest.homepage),
        ("docs", &manifest.docs),
        ("terms", &manifest.terms),
    ];
    for (key, url) in urls {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            out.push(violation(
                Rule::InvalidUrl,
                key,
                format!("{key} {url:?} must start with http:// or https://"),
            ));
        }
    }
    if manifest.tracking_issue == Some(0) {
        out.push(violation(
            Rule::InvalidTrackingIssue,
            "tracking_issue",
            "tracking_issue must be a GitHub issue number, which starts at 1",
        ));
    }
}

fn check_sections(manifest: &Manifest, out: &mut Vec<Violation>) {
    if manifest.stt.is_none() && manifest.tts.is_none() {
        out.push(violation(
            Rule::NoSpeechSection,
            "stt",
            "manifest has neither an stt nor a tts section",
        ));
    }
    let sections = [
        ("stt", manifest.stt.as_ref(), STT_CAPABILITIES),
        ("tts", manifest.tts.as_ref(), TTS_CAPABILITIES),
        ("common", Some(&manifest.common), COMMON_CAPABILITIES),
    ];
    for (name, section, known) in sections {
        if let Some(section) = section {
            check_section(name, section, known, out);
        }
    }
}

fn check_section(name: &str, section: &Section, known: &[&str], out: &mut Vec<Violation>) {
    for (key, capability) in &section.capabilities {
        let path = format!("{name}.capabilities.{key}");
        if known.contains(&key.as_str()) {
            check_capability(&path, capability, out);
        } else {
            out.push(violation(
                Rule::UnknownCapability,
                path,
                format!("{key:?} is not a capability of the {name} section"),
            ));
        }
    }
    for key in known {
        if !section.capabilities.contains_key(*key) {
            out.push(violation(
                Rule::MissingCapability,
                format!("{name}.capabilities.{key}"),
                format!("the {name} section does not state {key:?}"),
            ));
        }
    }
}

fn check_capability(path: &str, capability: &Capability, out: &mut Vec<Violation>) {
    let status = capability.status;
    let needs_note = matches!(
        status,
        Status::Partial | Status::Planned | Status::Unsupported
    );
    let has_note = capability
        .note
        .as_deref()
        .is_some_and(|note| !note.trim().is_empty());
    if needs_note && !has_note {
        out.push(violation(
            Rule::NoteRequired,
            path,
            "a partial, planned or unsupported capability needs a note",
        ));
    }
    if status == Status::Done && capability.live_verified.is_none() {
        out.push(violation(
            Rule::LiveVerifiedRequired,
            path,
            "a done capability needs a live_verified date",
        ));
    }
    if matches!(status, Status::Planned | Status::Unsupported) && capability.live_verified.is_some()
    {
        out.push(violation(
            Rule::LiveVerifiedNotAllowed,
            path,
            "a planned or unsupported capability cannot have a live_verified date",
        ));
    }
}

fn check_section_models(manifest: &Manifest, out: &mut Vec<Violation>) {
    let sections = [
        ("stt", manifest.stt.is_some(), Kind::Stt),
        ("tts", manifest.tts.is_some(), Kind::Tts),
    ];
    for (name, present, kind) in sections {
        if present && !manifest.models.iter().any(|model| model.kind == kind) {
            out.push(violation(
                Rule::SectionWithoutModel,
                name,
                format!("the {name} section is present but no model has kind = {name:?}"),
            ));
        }
    }
}

fn check_models(manifest: &Manifest, out: &mut Vec<Violation>) {
    for (index, model) in manifest.models.iter().enumerate() {
        let key = format!("models.{}", model.id);
        let has_section = match model.kind {
            Kind::Stt => manifest.stt.is_some(),
            Kind::Tts => manifest.tts.is_some(),
        };
        if !has_section {
            out.push(violation(
                Rule::ModelKindWithoutSection,
                key.clone(),
                format!(
                    "model {:?} is {:?} but that section is absent",
                    model.id, model.kind
                ),
            ));
        }
        let seen = manifest.models[..index]
            .iter()
            .any(|earlier| earlier.id == model.id && earlier.kind == model.kind);
        if seen {
            out.push(violation(
                Rule::DuplicateModel,
                key.clone(),
                format!("model {:?} is listed more than once for its kind", model.id),
            ));
        }
        if !price_unit_fits(model) {
            out.push(violation(
                Rule::PriceUnitMismatch,
                key.clone(),
                format!(
                    "model {:?} is priced in a unit that does not fit its kind",
                    model.id
                ),
            ));
        }
        check_price_amount(&key, model, out);
        check_limits(&key, model, out);
    }
}

fn check_price_amount(key: &str, model: &Model, out: &mut Vec<Violation>) {
    let Some(price) = &model.price else {
        return;
    };
    if !price.amount.is_finite() || price.amount < 0.0 {
        out.push(violation(
            Rule::InvalidPrice,
            format!("{key}.price.amount"),
            format!(
                "model {:?} has price {}, which is not a finite amount of zero or more",
                model.id, price.amount
            ),
        ));
    }
}

fn check_limits(key: &str, model: &Model, out: &mut Vec<Violation>) {
    let limits = [
        ("max_clip_seconds", model.max_clip_seconds.map(u64::from)),
        ("max_bytes", model.max_bytes),
        ("max_chars", model.max_chars.map(u64::from)),
    ];
    for (name, value) in limits {
        if value == Some(0) {
            out.push(violation(
                Rule::InvalidLimit,
                format!("{key}.{name}"),
                format!(
                    "model {:?} has {name} = 0; omit a limit that is unknown",
                    model.id
                ),
            ));
        }
    }
}

fn price_unit_fits(model: &Model) -> bool {
    let Some(price) = &model.price else {
        return true;
    };
    match model.kind {
        Kind::Stt => matches!(
            price.unit,
            PriceUnit::UsdPerAudioHour | PriceUnit::InrPerAudioHour
        ),
        Kind::Tts => matches!(
            price.unit,
            PriceUnit::UsdPerMillionChars | PriceUnit::InrPerMillionChars
        ),
    }
}
