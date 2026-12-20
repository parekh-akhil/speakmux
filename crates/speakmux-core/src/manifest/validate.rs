//! Semantic rules a parsed manifest must satisfy.

mod limits;

use self::limits::check_limits;
use super::{
    COMMON_CAPABILITIES, Capability, Evidence, Kind, Manifest, Model, PriceUnit, SCHEMA_VERSION,
    STT_CAPABILITIES, Section, SectionName, Status, TTS_CAPABILITIES, evidence,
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
    /// A done capability backed by a test or a live test has no `live_verified`
    /// date. Capabilities backed by recordings or a page need none.
    LiveVerifiedRequired,
    /// A planned or unsupported capability, or any model override, has a
    /// `live_verified` date.
    LiveVerifiedNotAllowed,
    /// `stt` or `tts` is absent. Each must be filled in or carry an
    /// `unsupported_reason`.
    MissingSection,
    /// An `unsupported_reason` is misused: the reason is blank, the section
    /// also lists capabilities, a model has the kind of a section that carries
    /// a reason, or the `common` section carries a reason at all.
    ReasonWithContent,
    /// A model overrides a capability that is not valid for the model's kind.
    ModelOverrideUnknown,
    /// A model overrides a capability with `done`, which only the provider sets.
    ModelOverrideDone,
    /// A model override has no note.
    ModelOverrideNoteRequired,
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
    /// A price amount is NaN, infinite or negative, or the price's `source`
    /// is not an `https://` address.
    InvalidPrice,
    /// `name` is empty or only whitespace.
    EmptyName,
    /// `homepage`, `docs` or `terms` does not start with `http://` or `https://`.
    InvalidUrl,
    /// `tracking_issue` is 0, which no GitHub issue has.
    InvalidTrackingIssue,
    /// A model's `max_clip_seconds`, `max_bytes` or `max_chars` is 0.
    InvalidLimit,
    /// A name in a model's `input_formats` or `output_formats` is not one of
    /// the format names of
    /// [`AudioFormat::manifest_names`](crate::speech::AudioFormat::manifest_names).
    UnknownFormat,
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
    let sides = [
        (
            "stt",
            SectionName::Stt,
            manifest.stt.as_ref(),
            STT_CAPABILITIES,
        ),
        (
            "tts",
            SectionName::Tts,
            manifest.tts.as_ref(),
            TTS_CAPABILITIES,
        ),
    ];
    for (name, which, section, known) in sides {
        match section {
            Some(section) => check_section(name, which, section, known, out),
            None => out.push(violation(
                Rule::MissingSection,
                name,
                format!(
                    "the {name} section is absent; fill it in or give it an unsupported_reason"
                ),
            )),
        }
    }
    check_common_section(&manifest.common, out);
}

fn check_common_section(section: &Section, out: &mut Vec<Violation>) {
    if section.unsupported_reason.is_some() {
        out.push(violation(
            Rule::ReasonWithContent,
            "common.unsupported_reason",
            "the common section cannot be unsupported; it must state its capabilities",
        ));
    }
    check_capabilities(
        "common",
        SectionName::Common,
        section,
        COMMON_CAPABILITIES,
        out,
    );
}

fn check_section(
    name: &str,
    which: SectionName,
    section: &Section,
    known: &[&str],
    out: &mut Vec<Violation>,
) {
    let Some(reason) = &section.unsupported_reason else {
        check_capabilities(name, which, section, known, out);
        return;
    };
    if reason.trim().is_empty() {
        out.push(violation(
            Rule::ReasonWithContent,
            format!("{name}.unsupported_reason"),
            format!("the {name} unsupported_reason is blank; state why the provider has no {name}"),
        ));
    }
    if !section.capabilities.is_empty() {
        out.push(violation(
            Rule::ReasonWithContent,
            name,
            format!(
                "the {name} section has an unsupported_reason, so it must list no capabilities"
            ),
        ));
    }
}

fn check_capabilities(
    name: &str,
    which: SectionName,
    section: &Section,
    known: &[&str],
    out: &mut Vec<Violation>,
) {
    for (key, capability) in &section.capabilities {
        let path = format!("{name}.capabilities.{key}");
        if known.contains(&key.as_str()) {
            check_capability(&path, evidence(which, key), capability, out);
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

fn check_capability(
    path: &str,
    kind: Option<Evidence>,
    capability: &Capability,
    out: &mut Vec<Violation>,
) {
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
    let needs_live_date = matches!(kind, Some(Evidence::Test | Evidence::LiveTest));
    if status == Status::Done && needs_live_date && capability.live_verified.is_none() {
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
        ("stt", manifest.stt.as_ref(), Kind::Stt),
        ("tts", manifest.tts.as_ref(), Kind::Tts),
    ];
    for (name, section, kind) in sections {
        let needs_models = section.is_some_and(|section| section.unsupported_reason.is_none());
        if needs_models && !manifest.models.iter().any(|model| model.kind == kind) {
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
        check_model_section(manifest, model, &key, out);
        check_overrides(&key, model, out);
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

fn check_model_section(manifest: &Manifest, model: &Model, key: &str, out: &mut Vec<Violation>) {
    let section = match model.kind {
        Kind::Stt => manifest.stt.as_ref(),
        Kind::Tts => manifest.tts.as_ref(),
    };
    match section {
        None => out.push(violation(
            Rule::ModelKindWithoutSection,
            key,
            format!(
                "model {:?} is {:?} but that section is absent",
                model.id, model.kind
            ),
        )),
        Some(section) if section.unsupported_reason.is_some() => out.push(violation(
            Rule::ReasonWithContent,
            key,
            format!(
                "model {:?} is {:?} but that section has an unsupported_reason",
                model.id, model.kind
            ),
        )),
        Some(_) => {}
    }
}

fn check_overrides(key: &str, model: &Model, out: &mut Vec<Violation>) {
    let known = match model.kind {
        Kind::Stt => STT_CAPABILITIES,
        Kind::Tts => TTS_CAPABILITIES,
    };
    for (name, capability) in &model.capabilities {
        let path = format!("{key}.capabilities.{name}");
        if !known.contains(&name.as_str()) {
            out.push(violation(
                Rule::ModelOverrideUnknown,
                path,
                format!(
                    "{name:?} is not a capability of a {:?} model; model {:?} cannot override it",
                    model.kind, model.id
                ),
            ));
            continue;
        }
        if capability.live_verified.is_some() {
            out.push(violation(
                Rule::LiveVerifiedNotAllowed,
                path.clone(),
                "a model override cannot have a live_verified date; set it on the model",
            ));
        }
        if capability.status == Status::Done {
            out.push(violation(
                Rule::ModelOverrideDone,
                path.clone(),
                "a model may only lower a capability; done is set for the provider",
            ));
        }
        let has_note = capability
            .note
            .as_deref()
            .is_some_and(|note| !note.trim().is_empty());
        if !has_note {
            out.push(violation(
                Rule::ModelOverrideNoteRequired,
                path,
                "a model override needs a note saying what differs for this model",
            ));
        }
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
    let after_scheme = price.source.strip_prefix("https://").unwrap_or_default();
    if after_scheme.is_empty() || after_scheme.chars().any(char::is_whitespace) {
        out.push(violation(
            Rule::InvalidPrice,
            format!("{key}.price.source"),
            format!(
                "model {:?} has a price whose source {:?} is not the https:// address of the \
                 page it was read from",
                model.id, price.source
            ),
        ));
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
