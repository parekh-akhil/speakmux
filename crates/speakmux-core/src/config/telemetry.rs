//! `[telemetry]`: whether the gateway sends its weekly usage counts to the
//! speakmux project (decision record 0019).

use super::raw::RawTelemetry;

/// `[telemetry]`: the usage counts for the speakmux project. Off unless the
/// owner turns them on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TelemetryConfig {
    /// Whether one report a week is sent. Default `false`.
    pub enabled: bool,
    /// Whether the file says either. An owner who has said no is not asked
    /// again.
    pub decided: bool,
}

impl TelemetryConfig {
    /// Every field of `[telemetry]`: its name as the file writes it, and its
    /// value as the file would write it.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self {
            enabled,
            decided: _,
        } = self;
        vec![("enabled", enabled.to_string())]
    }
}

/// What `[telemetry]` sets.
pub(super) fn telemetry(raw: &RawTelemetry) -> TelemetryConfig {
    TelemetryConfig {
        enabled: raw.enabled.unwrap_or_default(),
        decided: raw.enabled.is_some(),
    }
}
