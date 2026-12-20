//! The warnings in the report of `speakmux check-config`: what is valid and
//! may still be a mistake.

use speakmux_core::config::Config;
use speakmux_providers::check;

/// One line for each warning of `config` ([`check::warnings`]), each
/// starting with `Warning:`.
pub(super) fn unlisted_models(config: &Config) -> Vec<String> {
    check::warnings(config)
        .into_iter()
        .map(|warning| format!("Warning: {}", warning.message))
        .collect()
}
