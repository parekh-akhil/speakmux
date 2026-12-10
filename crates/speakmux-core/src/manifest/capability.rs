//! Capability names a manifest may declare, per section.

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
