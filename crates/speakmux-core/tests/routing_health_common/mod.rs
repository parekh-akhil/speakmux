//! Helpers shared by the tests of the health tracker.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::time::Duration;

use speakmux_core::config::HealthConfig;
use speakmux_core::routing::health::{Cause, HealthTracker, State};
use speakmux_core::routing::target::TargetId;
use speakmux_core::speech::{ErrorKind, ProviderError};
use tokio::time::Instant;

use crate::routing_kinds::kinds;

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

/// Records `count` timeouts for `target`, each of a call that started and
/// failed at `now`.
pub fn fail(tracker: &HealthTracker, target: &TargetId, count: u32, now: Instant) {
    for _ in 0..count {
        tracker.record_failure(target, &timeout(), now, now);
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

/// What each failure does, written by hand from point 5 of decision record
/// 0005 and not from the code. Every kind has a row without a status, with a
/// status below 500 and with one of 500 or above; `Upstream`, the one kind
/// whose status decides, has each status worth telling apart.
const TABLE: [(ErrorKind, Option<u16>, Effect); 36] = [
    (ErrorKind::Auth, None, Effect::Auth),
    (ErrorKind::Auth, Some(400), Effect::Auth),
    (ErrorKind::Auth, Some(503), Effect::Auth),
    (ErrorKind::Quota, None, Effect::Quota),
    (ErrorKind::Quota, Some(400), Effect::Quota),
    (ErrorKind::Quota, Some(503), Effect::Quota),
    (ErrorKind::Timeout, None, Effect::Counts),
    (ErrorKind::Timeout, Some(400), Effect::Counts),
    (ErrorKind::Timeout, Some(503), Effect::Counts),
    (ErrorKind::Transport, None, Effect::Counts),
    (ErrorKind::Transport, Some(400), Effect::Counts),
    (ErrorKind::Transport, Some(503), Effect::Counts),
    (ErrorKind::UnsupportedCapability, None, Effect::Nothing),
    (ErrorKind::UnsupportedCapability, Some(400), Effect::Nothing),
    (ErrorKind::UnsupportedCapability, Some(503), Effect::Nothing),
    (ErrorKind::UnsupportedLanguage, None, Effect::Nothing),
    (ErrorKind::UnsupportedLanguage, Some(400), Effect::Nothing),
    (ErrorKind::UnsupportedLanguage, Some(503), Effect::Nothing),
    (ErrorKind::UnsupportedFormat, None, Effect::Nothing),
    (ErrorKind::UnsupportedFormat, Some(400), Effect::Nothing),
    (ErrorKind::UnsupportedFormat, Some(503), Effect::Nothing),
    (ErrorKind::InputTooLarge, None, Effect::Nothing),
    (ErrorKind::InputTooLarge, Some(400), Effect::Nothing),
    (ErrorKind::InputTooLarge, Some(503), Effect::Nothing),
    (ErrorKind::InvalidRequest, None, Effect::Nothing),
    (ErrorKind::InvalidRequest, Some(400), Effect::Nothing),
    (ErrorKind::InvalidRequest, Some(503), Effect::Nothing),
    (ErrorKind::InvalidResponse, None, Effect::Nothing),
    (ErrorKind::InvalidResponse, Some(400), Effect::Nothing),
    (ErrorKind::InvalidResponse, Some(503), Effect::Nothing),
    (ErrorKind::Upstream, None, Effect::Counts),
    (ErrorKind::Upstream, Some(400), Effect::Nothing),
    (ErrorKind::Upstream, Some(404), Effect::Nothing),
    (ErrorKind::Upstream, Some(499), Effect::Nothing),
    (ErrorKind::Upstream, Some(500), Effect::Counts),
    (ErrorKind::Upstream, Some(503), Effect::Counts),
];

/// Every row of the table as an error with what it does. The list of every
/// error kind does not compile until a kind that is added has a place in it,
/// and this fails until that kind has its rows here.
pub fn failures() -> Vec<(ProviderError, Effect)> {
    for kind in kinds() {
        for status in [None, Some(400), Some(503)] {
            let rows = TABLE
                .iter()
                .filter(|(of, with, _)| *of == kind && *with == status);
            assert_eq!(rows.count(), 1, "{kind:?} with status {status:?}");
        }
    }
    TABLE
        .iter()
        .map(|(kind, status, effect)| {
            let failure = match status {
                Some(status) => error(*kind).with_status(*status),
                None => error(*kind),
            };
            (failure, *effect)
        })
        .collect()
}
