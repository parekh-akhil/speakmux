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
//! A failure that counts is left out when its call began before the
//! target's last cooldown did: see [`HealthTracker`].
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
    /// The last cooldown that started since the last success. It may have
    /// ended already.
    cooldown: Option<Cooldown>,
}

/// One cooldown of a target: the time from `began` to `until`.
#[derive(Debug, Clone, Copy)]
struct Cooldown {
    /// When it started. A call that began no later than this was under way
    /// when the cooldown started.
    began: Instant,
    /// When it ends.
    until: Instant,
    /// Why the target is set aside.
    cause: Cause,
}

impl Cooldown {
    /// This cooldown, still running, joined with one of `cause` that would
    /// end at `until`. The later end stays. The cause is a rejected key when
    /// either is one, and otherwise the cause of the one that ends later; on
    /// a tie the running one.
    fn joined(self, until: Instant, cause: Cause) -> Self {
        let cause = if self.cause == Cause::Auth || cause == Cause::Auth {
            Cause::Auth
        } else if until > self.until {
            cause
        } else {
            self.cause
        };
        Self {
            began: self.began,
            until: self.until.max(until),
            cause,
        }
    }
}

impl Record {
    /// The cooldown that is still running at `now`.
    fn running(&self, now: Instant) -> Option<Cooldown> {
        self.cooldown.filter(|cooldown| cooldown.until > now)
    }

    /// Whether a failure at `now` of a call that began at `started` is left
    /// uncounted: a cooldown is running, or the call began no later than the
    /// last cooldown did.
    fn covers(&self, started: Instant, now: Instant) -> bool {
        self.cooldown
            .is_some_and(|cooldown| cooldown.until > now || started <= cooldown.began)
    }

    /// Starts a cooldown of `length` and `cause` at `now`, or joins it with
    /// the one that is running.
    fn cool_down(&mut self, now: Instant, length: Duration, cause: Cause) {
        let until = after(now, length);
        self.cooldown = Some(match self.running(now) {
            Some(running) => running.joined(until, cause),
            None => Cooldown {
                began: now,
                until,
                cause,
            },
        });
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
/// - While a cooldown runs, a counted failure changes nothing. Nor does one
///   whose call began before the target's last cooldown did, or at the same
///   moment, however late it fails: the cooldown has already answered for
///   that time. So calls that were under way when a cooldown started neither
///   lengthen it nor start the next, doubled one. A call that began while
///   the cooldown ran (the one call a chain makes when no other target is
///   left) and fails after its end does count.
/// - A quota or auth error always applies, whenever its call began: it says
///   something about the key. When a cooldown is running the two are
///   joined, and the later end stays.
/// - A rejected key stays marked as one. An auth error makes the cause
///   [`Cause::Auth`] whatever was running, and until that cooldown has ended
///   no quota error changes the cause or shortens it; one that ends later
///   lengthens it, still as [`Cause::Auth`]. Otherwise the cause is the one
///   of the cooldown that ends later, and on a tie the one that was running.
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

    /// Records that a call to `target`, which began at `started`, failed
    /// with `error` at `now`, and starts a cooldown when the rules of
    /// [`HealthTracker`] say so.
    ///
    /// A disabled tracker does nothing, and so does an error that is not the
    /// provider's fault.
    pub fn record_failure(
        &self,
        target: &TargetId,
        error: &ProviderError,
        started: Instant,
        now: Instant,
    ) {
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
            Effect::Counts => self.count(record, started, now),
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
            Some(Cooldown { until, cause, .. }) => State::CoolingDown { until, cause },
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

    /// Counts one failure at `now` of a call that began at `started`, and
    /// starts a failure cooldown when the count has reached the threshold.
    /// Nothing changes when a cooldown covers the failure.
    fn count(&self, record: &mut Record, started: Instant, now: Instant) {
        if record.covers(started, now) {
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
