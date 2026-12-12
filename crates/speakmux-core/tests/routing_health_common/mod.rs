//! Helpers shared by the tests of the health tracker.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use speakmux_core::config::HealthConfig;
use speakmux_core::routing::health::{Cause, HealthTracker, State};
use speakmux_core::routing::target::TargetId;
use speakmux_core::speech::{ErrorKind, ProviderError};
use tokio::time::Instant;

pub const QUOTA: Duration = Duration::from_secs(40);
pub const AUTH: Duration = Duration::from_secs(500);
pub const FIRST: Duration = Duration::from_secs(10);
pub const LONGEST: Duration = Duration::from_secs(35);
pub const TICK: Duration = Duration::from_millis(1);

/// Values that differ from the defaults and from each other. The quota and
/// auth cooldowns are longer than the longest failure cooldown on purpose.
pub fn config() -> HealthConfig {
    HealthConfig {
        enabled: true,
        quota_cooldown_ms: 40_000,
        auth_cooldown_ms: 500_000,
        failure_threshold: 3,
        failure_cooldown_ms: 10_000,
        max_cooldown_ms: 35_000,
    }
}

pub fn tracker() -> HealthTracker {
    HealthTracker::new(&config())
}

pub fn target(provider: &str, credential: usize, model: &str) -> TargetId {
    TargetId {
        provider: provider.to_owned(),
        credential,
        model: model.to_owned(),
    }
}

pub fn one() -> TargetId {
    target("first", 0, "model-a")
}

pub fn error(kind: ErrorKind) -> ProviderError {
    ProviderError::new(kind, "upstream said no")
}

pub fn timeout() -> ProviderError {
    error(ErrorKind::Timeout)
}

pub fn cooling(until: Instant, cause: Cause) -> State {
    State::CoolingDown { until, cause }
}

/// Records `count` timeouts for `target`, all at `now`.
pub fn fail(tracker: &HealthTracker, target: &TargetId, count: u32, now: Instant) {
    for _ in 0..count {
        tracker.record_failure(target, &timeout(), now);
    }
}

/// What a failure does to a target that has no cooldown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Starts a quota cooldown.
    Quota,
    /// Starts the cooldown of a rejected key.
    Auth,
    /// Counts toward the failure threshold.
    Counts,
    /// Changes nothing.
    Nothing,
}

/// Every error kind, with a status where the status decides. The match has
/// no arm for "any other kind", so a kind that is added does not compile
/// here until it has a row.
pub fn effect(kind: ErrorKind, status: Option<u16>) -> Effect {
    match kind {
        ErrorKind::Quota => Effect::Quota,
        ErrorKind::Auth => Effect::Auth,
        ErrorKind::Timeout | ErrorKind::Transport => Effect::Counts,
        ErrorKind::Upstream => match status {
            Some(status) if status < 500 => Effect::Nothing,
            Some(_) | None => Effect::Counts,
        },
        ErrorKind::UnsupportedCapability
        | ErrorKind::UnsupportedLanguage
        | ErrorKind::UnsupportedFormat
        | ErrorKind::InputTooLarge
        | ErrorKind::InvalidRequest
        | ErrorKind::InvalidResponse => Effect::Nothing,
    }
}

pub const KINDS: [ErrorKind; 11] = [
    ErrorKind::Auth,
    ErrorKind::Quota,
    ErrorKind::Timeout,
    ErrorKind::Transport,
    ErrorKind::UnsupportedCapability,
    ErrorKind::UnsupportedLanguage,
    ErrorKind::UnsupportedFormat,
    ErrorKind::InputTooLarge,
    ErrorKind::InvalidRequest,
    ErrorKind::InvalidResponse,
    ErrorKind::Upstream,
];

/// Every kind without a status and with each status worth telling apart.
pub fn failures() -> Vec<(ProviderError, Effect)> {
    let statuses = [None, Some(400), Some(404), Some(499), Some(500), Some(503)];
    let mut all = Vec::new();
    for kind in KINDS {
        for status in statuses {
            let failure = match status {
                Some(status) => error(kind).with_status(status),
                None => error(kind),
            };
            all.push((failure, effect(kind, status)));
        }
    }
    all
}
