//! Capability names a manifest may declare, per section, and the evidence each needs.

use super::{Kind, Manifest, Model, Status};

/// Capability names valid in the `[stt.capabilities]` table.
pub const STT_CAPABILITIES: &[&str] = &[
    "sync",
    "language_hint",
    "language_detect",
    "prompt",
    "word_timestamps",
    "verbose",
    "confidence",
    "max_clip",
    "live",
    "live_partials",
];

/// Capability names valid in the `[tts.capabilities]` table.
pub const TTS_CAPABILITIES: &[&str] = &[
    "synthesis",
    "voices",
    "speed",
    "format_wav",
    "format_pcm",
    "format_mp3",
    "format_opus",
    "chunking",
    "stream",
];

/// Capability names valid in the `[common.capabilities]` table.
pub const COMMON_CAPABILITIES: &[&str] = &[
    "error_mapping",
    "quota_detection",
    "multi_credential",
    "outbound_proxy",
    "passthrough",
    "cost_estimate",
    "recorded_tests",
    "live_test",
    "docs_page",
];

/// The group of capabilities a key belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionName {
    /// The `[stt]` section.
    Stt,
    /// The `[tts]` section.
    Tts,
    /// The `[common]` section.
    Common,
}

/// The kind of evidence that backs a capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    /// A test in the provider's module.
    Test,
    /// At least one file in the provider's `recordings/` folder.
    Recordings,
    /// At least one test named `live_...` in the provider's module.
    LiveTest,
    /// The page `docs/providers/<id>.md`.
    Page,
}

/// Returns the evidence `key` needs in `section`, or `None` when `key` is not
/// a capability of that section.
#[must_use]
pub fn evidence(section: SectionName, key: &str) -> Option<Evidence> {
    let known = match section {
        SectionName::Stt => STT_CAPABILITIES,
        SectionName::Tts => TTS_CAPABILITIES,
        SectionName::Common => COMMON_CAPABILITIES,
    };
    if !known.contains(&key) {
        return None;
    }
    Some(match (section, key) {
        (SectionName::Common, "recorded_tests") => Evidence::Recordings,
        (SectionName::Common, "live_test") => Evidence::LiveTest,
        (SectionName::Common, "docs_page") => Evidence::Page,
        _ => Evidence::Test,
    })
}

/// Returns the status of capability `key` for `model`: the model's own
/// override when it has one, otherwise the provider's status for the model's
/// kind.
///
/// Returns `None` when the model's section is absent or carries an
/// `unsupported_reason`, or when neither the model nor the section states
/// `key`.
#[must_use]
pub fn effective_status(manifest: &Manifest, model: &Model, key: &str) -> Option<Status> {
    let section = match model.kind {
        Kind::Stt => manifest.stt.as_ref(),
        Kind::Tts => manifest.tts.as_ref(),
    }?;
    if section.unsupported_reason.is_some() {
        return None;
    }
    model
        .capabilities
        .get(key)
        .or_else(|| section.capabilities.get(key))
        .map(|capability| capability.status)
}
