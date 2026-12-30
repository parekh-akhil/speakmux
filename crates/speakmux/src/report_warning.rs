//! The warnings in the report of `speakmux check-config`: what is valid and
//! may still be a mistake.

use speakmux_core::config::Config;
use speakmux_providers::check;
use speakmux_server::telemetry::KEPT_DAYS;

/// One line for each warning of `config` ([`check::warnings`]), each
/// starting with `Warning:`.
pub(super) fn unlisted_models(config: &Config) -> Vec<String> {
    check::warnings(config)
        .into_iter()
        .map(|warning| format!("Warning: {}", warning.message))
        .collect()
}

/// One line for each warning about what pass-through reaches
/// ([`check::pass_through_warnings`]), each starting with `Warning:`.
pub(super) fn pass_through(config: &Config) -> Vec<String> {
    check::pass_through_warnings(config)
        .into_iter()
        .map(|warning| format!("Warning: {warning}"))
        .collect()
}

/// A line when the usage counts are on and the usage log they are made from
/// is off or too short.
pub(super) fn telemetry(config: &Config) -> Option<String> {
    let kept = config.usage.enabled && config.usage.retention_days >= KEPT_DAYS;
    (config.telemetry.enabled && !kept).then(|| {
        format!(
            "Warning: `[telemetry]`: no usage counts are sent, because they are made from the \
             usage log, and `[usage]` turns that off or keeps fewer than {KEPT_DAYS} days"
        )
    })
}

/// One line for each warning about where the metrics of `config` go
/// ([`check::metrics_warnings`]), each starting with `Warning:`.
pub(super) fn metrics(config: &Config) -> Vec<String> {
    check::metrics_warnings(config)
        .into_iter()
        .map(|warning| format!("Warning: {warning}"))
        .collect()
}

/// One line for each warning about the proxies of `config`
/// ([`check::proxy_warnings`]), each starting with `Warning:`.
pub(super) fn proxies(config: &Config) -> Vec<String> {
    check::proxy_warnings(config)
        .into_iter()
        .map(|warning| format!("Warning: {warning}"))
        .collect()
}
