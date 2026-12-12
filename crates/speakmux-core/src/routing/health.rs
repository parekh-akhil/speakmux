//! The health tracker: which targets failed lately and are cooling down, so
//! that a chain can skip them without calling them.
//!
//! A failure has one of four effects, by its kind:
//!
//! | Error kind | Effect |
//! | --- | --- |
//! | `Quota` | A cooldown at once: the wait the provider asked for, or `quota_cooldown_ms` when it gave none |
//! | `Auth` | A cooldown of `auth_cooldown_ms` at once |
//! | `Timeout`, `Transport`, `Upstream` with status 500 or above or with no status | Counts toward `failure_threshold`; reaching it starts a cooldown of `failure_cooldown_ms` |
//! | `InvalidRequest`, `InputTooLarge`, `InvalidResponse`, the three `Unsupported` kinds, `Upstream` below 500 | None: it is not counted and clears nothing |
//!
//! The tracker records and answers, and nothing more. It does not read a
//! clock: the caller passes the time in. It does not choose a target either;
//! [`State`] tells the caller when a cooldown ends and why it started.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

use super::target::TargetId;
use crate::config::HealthConfig;
use crate::speech::{ErrorKind, ProviderError};

/// Why a target is cooling down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cause {
    /// The account was out of quota or rate limited.
    Quota,
    /// The provider rejected the credential. The target is not worth a call
    /// before the cooldown ends: the same key would be rejected again.
    Auth,
    /// The target failed several times in a row.
    Failures,
}

/// Whether a target may be called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The target has no running cooldown.
    Available,
    /// The target is cooling down and should be skipped.
    CoolingDown {
        /// When the cooldown ends. From this time on the target is
        /// [`State::Available`].
        until: Instant,
        /// Why the cooldown started.
        cause: Cause,
    },
}

/// What a failure of one kind does to a target.
enum Effect {
    /// Starts a quota cooldown.
    Quota,
    /// Starts the cooldown of a rejected key.
    Auth,
    /// Counts toward the failure threshold.
    Counts,
    /// Changes nothing.
    Nothing,
}

impl Effect {
    /// The effect of `error`. An `Upstream` error counts unless it has a
    /// status below 500.
    fn of(error: &ProviderError) -> Self {
        // No arm for "any other kind": a kind that is added does not compile
        // until it is placed here.
        match error.kind() {
            ErrorKind::Quota => Self::Quota,
            ErrorKind::Auth => Self::Auth,
            ErrorKind::Timeout | ErrorKind::Transport => Self::Counts,
            ErrorKind::Upstream => match error.status() {
                Some(status) if status < 500 => Self::Nothing,
                Some(_) | None => Self::Counts,
            },
            ErrorKind::UnsupportedCapability
            | ErrorKind::UnsupportedLanguage
            | ErrorKind::UnsupportedFormat
            | ErrorKind::InputTooLarge
            | ErrorKind::InvalidRequest
            | ErrorKind::InvalidResponse => Self::Nothing,
        }
    }
}

/// What the tracker remembers about one target.
#[derive(Debug, Default)]
struct Record {
    /// Counted failures since the last success.
    failures: u32,
    /// Failure cooldowns started since the last success. Each one doubles the
    /// next.
    repeats: u32,
    /// The last cooldown that started since the last success: when it ends
    /// and why. It may have ended already.
    cooldown: Option<(Instant, Cause)>,
}

impl Record {
    /// The cooldown that is still running at `now`.
    fn running(&self, now: Instant) -> Option<(Instant, Cause)> {
        self.cooldown.filter(|(until, _)| *until > now)
    }

    /// Starts a cooldown of `length` at `now`, unless one is running that
    /// ends at the same time or later.
    fn cool_down(&mut self, now: Instant, length: Duration, cause: Cause) {
        let until = after(now, length);
        if self.running(now).is_none_or(|(running, _)| running < until) {
            self.cooldown = Some((until, cause));
        }
    }
}

/// The recent failures of every target of one chain, built from the chain's
/// `[health]` section.
///
/// It is shared between the requests of the chain: every method takes
/// `&self`, and the tracker is `Send` and `Sync`. Its lock is held only
/// inside a method, never while a caller waits for anything.
///
/// Rules:
///
/// - A cooldown ends at its time: at `until` the target is available again,
///   and no call is needed to make it so.
/// - A quota cooldown lasts as long as the provider asked, held to
///   `max_cooldown_ms`, so that a provider cannot set a target aside for
///   longer than the configuration allows. `quota_cooldown_ms` and
///   `auth_cooldown_ms` are used as configured, whatever `max_cooldown_ms`
///   is.
/// - Reaching `failure_threshold` starts a cooldown of `failure_cooldown_ms`.
///   After it has ended, the next counted failure starts one again at once,
///   twice as long, and so on up to `max_cooldown_ms`, until a success.
/// - A success ends a running cooldown and clears the failure count and the
///   doubling: a target that answered correctly is not kept aside, whatever
///   set it aside. So a target that is tried while it cools down, because
///   no other is left, is back in use as soon as it answers, and its next
///   failures need the threshold again and start from the first cooldown
///   length.
/// - While a cooldown runs, a counted failure changes nothing, so calls that
///   were under way when it started do not lengthen or double it. A quota or
///   auth error then replaces the cooldown only if its own ends later.
/// - A quota or auth error leaves the failure count and the doubling as they
///   are.
///
/// The tracker holds one small record per target that ever had a quota
/// error, an auth error or a counted failure. Targets come from the
/// configuration, so the memory is bounded by the configuration and does not
/// grow with the number of requests. Nothing is kept when the gateway stops.
#[derive(Debug)]
pub struct HealthTracker {
    enabled: bool,
    quota_cooldown: Duration,
    auth_cooldown: Duration,
    failure_threshold: u32,
    failure_cooldown: Duration,
    max_cooldown: Duration,
    records: Mutex<HashMap<TargetId, Record>>,
}

impl HealthTracker {
    /// A tracker that knows no failure, with the values of `config`.
    #[must_use]
    pub fn new(config: &HealthConfig) -> Self {
        Self {
            enabled: config.enabled,
            quota_cooldown: config.quota_cooldown(),
            auth_cooldown: config.auth_cooldown(),
            failure_threshold: config.failure_threshold,
            failure_cooldown: config.failure_cooldown(),
            max_cooldown: config.max_cooldown(),
            records: Mutex::new(HashMap::new()),
        }
    }

    /// Records that a call to `target` succeeded: a cooldown that is running
    /// ends, and the failure count and the doubling of the cooldown start
    /// again from nothing. The target is [`State::Available`] at once.
    ///
    /// A disabled tracker does nothing.
    pub fn record_success(&self, target: &TargetId) {
        if !self.enabled {
            return;
        }
        if let Some(record) = self.lock().get_mut(target) {
            *record = Record::default();
        }
    }

    /// Records that a call to `target` failed with `error` at `now`, and
    /// starts a cooldown when the rules of [`HealthTracker`] say so.
    ///
    /// A disabled tracker does nothing, and so does an error that is not the
    /// provider's fault.
    pub fn record_failure(&self, target: &TargetId, error: &ProviderError, now: Instant) {
        if !self.enabled {
            return;
        }
        let effect = Effect::of(error);
        if matches!(effect, Effect::Nothing) {
            return;
        }
        let mut records = self.lock();
        let record = records.entry(target.clone()).or_default();
        match effect {
            Effect::Quota => {
                let length = error
                    .retry_after()
                    .map_or(self.quota_cooldown, |asked| asked.min(self.max_cooldown));
                record.cool_down(now, length, Cause::Quota);
            }
            Effect::Auth => record.cool_down(now, self.auth_cooldown, Cause::Auth),
            Effect::Counts => self.count(record, now),
            Effect::Nothing => {}
        }
    }

    /// Whether `target` may be called at `now`.
    ///
    /// [`State::CoolingDown`] while a cooldown runs, with its end and its
    /// cause; [`State::Available`] otherwise, and always from a disabled
    /// tracker. Nothing is changed by asking.
    #[must_use]
    pub fn state(&self, target: &TargetId, now: Instant) -> State {
        if !self.enabled {
            return State::Available;
        }
        let running = self
            .lock()
            .get(target)
            .and_then(|record| record.running(now));
        match running {
            Some((until, cause)) => State::CoolingDown { until, cause },
            None => State::Available,
        }
    }

    /// How many targets the tracker holds a record for. It is 0 for a
    /// disabled tracker, and never more than the number of targets that
    /// failed, however many calls were made.
    #[must_use]
    pub fn tracked(&self) -> usize {
        self.lock().len()
    }

    /// Counts one failure at `now`, and starts a failure cooldown when the
    /// count has reached the threshold. Nothing changes while a cooldown
    /// runs.
    fn count(&self, record: &mut Record, now: Instant) {
        if record.running(now).is_some() {
            return;
        }
        record.failures = record.failures.saturating_add(1);
        if record.failures < self.failure_threshold {
            return;
        }
        let length = 1_u32
            .checked_shl(record.repeats)
            .map_or(Duration::MAX, |factor| {
                self.failure_cooldown.saturating_mul(factor)
            })
            .min(self.max_cooldown);
        record.repeats = record.repeats.saturating_add(1);
        record.cool_down(now, length, Cause::Failures);
    }

    /// The records. A thread that panicked while it held the lock left them
    /// in a state every method can go on from, so the lock is taken all the
    /// same.
    fn lock(&self) -> MutexGuard<'_, HashMap<TargetId, Record>> {
        self.records.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The time `wait` after `now`. A time too far ahead for the clock to hold
/// becomes the farthest one found by halving the wait.
fn after(now: Instant, wait: Duration) -> Instant {
    std::iter::successors(Some(wait), |wait| Some(*wait / 2))
        .find_map(|wait| now.checked_add(wait))
        .unwrap_or(now)
}
