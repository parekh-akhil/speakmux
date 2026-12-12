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
//! A call that the caller cut because its time was over is no error of the
//! provider. It counts like a `Timeout` when the call had the whole time of
//! its step, and not at all when it had less: see
//! [`HealthTracker::record_cut`].
//!
//! A quota or auth cooldown belongs to the key: it sets aside every model
//! of the provider entry with that credential. The failures in a row and
//! their cooldown belong to the target: one key with one model.
//!
//! A failure that counts is left out when its call began before the
//! target's last cooldown did: see [`HealthTracker`].
//!
//! The tracker records and answers, and nothing more. It does not read a
//! clock: the caller passes the time in. It does not choose a target either;
//! [`State`] tells the caller when a cooldown ends, why it started and
//! whether the target is worth a call all the same.

mod record;

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

use self::record::{Cooldown, Records};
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

impl State {
    /// Whether a call to the target is worth making when no target is
    /// available at all. True for a target that is available. A target that
    /// is cooling down may answer all the same, so one of them is worth a
    /// try before a request is given up, except one whose key was rejected
    /// ([`Cause::Auth`]): the provider would reject the key again.
    #[must_use]
    pub fn worth_a_try(self) -> bool {
        match self {
            Self::Available => true,
            Self::CoolingDown { cause, .. } => match cause {
                Cause::Quota | Cause::Failures => true,
                Cause::Auth => false,
            },
        }
    }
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

/// The recent failures of every target of one chain, built from the chain's
/// `[health]` section.
///
/// It is shared between the requests of the chain: every method takes
/// `&self`, and the tracker is `Send` and `Sync`. Its lock is held only
/// inside a method, never while a caller waits for anything.
///
/// # What belongs to a key and what to a target
///
/// A target is a provider entry, one of its credentials and a model. A
/// quota or auth error is about the key, so its cooldown is kept for the
/// provider entry and the credential: every target with that key is set
/// aside, whatever its model. The failures in a row, and the cooldown they
/// start, are kept for the target alone: another model of the same key is
/// not touched by them. [`state`](Self::state) answers for a target with
/// both: where the two overlap they are one cooldown, from the start of the
/// first to the end of the last.
///
/// # Rules
///
/// - A cooldown ends at its time: at `until` the target is available again,
///   and no call is needed to make it so.
/// - A quota cooldown lasts as long as the provider asked, held to
///   `max_cooldown_ms`, so that a provider cannot set a key aside for
///   longer than the configuration allows. `quota_cooldown_ms` and
///   `auth_cooldown_ms` are used as configured, whatever `max_cooldown_ms`
///   is.
/// - Reaching `failure_threshold` starts a cooldown of `failure_cooldown_ms`.
///   After it has ended, the next counted failure starts one again at once,
///   twice as long, and so on up to `max_cooldown_ms`, until a success.
/// - A success of a call that began after the target's cooldown did ends
///   the cooldown, of the key and of the target, and clears the failure
///   count and the doubling: a target that answered correctly is not kept
///   aside, whatever set it aside. So a target that is tried while it cools
///   down, because no other is left, is back in use as soon as it answers,
///   and its next failures need the threshold again and start from the
///   first cooldown length.
/// - A success of a call that began before the cooldown did, or at the same
///   moment, changes nothing while the cooldown runs: the call was under
///   way when the target was set aside, and its answer says nothing of the
///   time since. With no cooldown running, any success clears the count and
///   the doubling.
/// - While a cooldown runs, a counted failure changes nothing. Nor does one
///   whose call began before the target's last cooldown did, or at the same
///   moment, however late it fails: the cooldown has already answered for
///   that time. So calls that were under way when a cooldown started neither
///   lengthen it nor start the next, doubled one. A call that began while
///   the cooldown ran (the one call a chain makes when no other target is
///   left) and fails after its end does count.
/// - A call that its caller cut counts as a failure only when it had the
///   whole time of its step ([`record_cut`](Self::record_cut)).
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
/// The tracker holds one small record per key that had a quota or auth
/// error, and one per target that had a counted failure, each until the
/// next success that clears it. Keys and targets come from the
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
    records: Mutex<Records>,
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
            records: Mutex::new(Records::default()),
        }
    }

    /// Records that a call to `target`, which began at `started`, succeeded
    /// at `now`. The cooldown of the target and of its key ends, and the
    /// failure count and the doubling of the cooldown start again from
    /// nothing, so that the target is [`State::Available`] at once.
    ///
    /// Nothing changes when the target is cooling down at `now` and the
    /// call began no later than that cooldown did. A disabled tracker does
    /// nothing.
    pub fn record_success(&self, target: &TargetId, started: Instant, now: Instant) {
        if !self.enabled {
            return;
        }
        let mut records = self.lock();
        let under_way = |cooldown: Cooldown| cooldown.outlasts(started, now);
        if !records.last(target).is_some_and(under_way) {
            records.clear(target);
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
        match Effect::of(error) {
            Effect::Quota => {
                let length = error
                    .retry_after()
                    .map_or(self.quota_cooldown, |asked| asked.min(self.max_cooldown));
                self.lock().set_key_aside(target, now, length, Cause::Quota);
            }
            Effect::Auth => {
                self.lock()
                    .set_key_aside(target, now, self.auth_cooldown, Cause::Auth);
            }
            Effect::Counts => self.count(target, started, now),
            Effect::Nothing => {}
        }
    }

    /// Records that the caller cut a call to `target` at `now` because the
    /// call's time was over. The call began at `started` and was given
    /// `had`; `whole` is the whole time of the step it was made in.
    ///
    /// The cut counts toward `failure_threshold`, like a `Timeout`, only
    /// when `had` is no less than `whole`: the target had all the time a
    /// step gives and did not answer. A call that got what an earlier call
    /// of the step left over was cut for want of time, which says nothing
    /// about its target, and changes nothing here.
    ///
    /// A timeout that the provider reported itself is an error like any
    /// other and goes to [`record_failure`](Self::record_failure). A
    /// disabled tracker does nothing.
    pub fn record_cut(
        &self,
        target: &TargetId,
        had: Duration,
        whole: Duration,
        started: Instant,
        now: Instant,
    ) {
        if self.enabled && had >= whole {
            self.count(target, started, now);
        }
    }

    /// Whether `target` may be called at `now`.
    ///
    /// [`State::CoolingDown`] while a cooldown of the target or of its key
    /// runs, with its end and its cause; [`State::Available`] otherwise, and
    /// always from a disabled tracker. Nothing is changed by asking.
    #[must_use]
    pub fn state(&self, target: &TargetId, now: Instant) -> State {
        if !self.enabled {
            return State::Available;
        }
        let last = self.lock().last(target);
        match last.filter(|cooldown| cooldown.runs(now)) {
            Some(Cooldown { until, cause, .. }) => State::CoolingDown { until, cause },
            None => State::Available,
        }
    }

    /// How many records the tracker holds: one for each key (a provider
    /// entry and one of its credentials) that had a quota or auth error,
    /// and one for each target that had a failure that counts, since the
    /// last success that cleared it. It is 0 for a disabled tracker, and
    /// never more than the keys and the targets that failed together,
    /// however many calls were made.
    #[must_use]
    pub fn tracked(&self) -> usize {
        self.lock().len()
    }

    /// Counts one failure at `now` of a call to `target` that began at
    /// `started`, and starts a failure cooldown when the count has reached
    /// the threshold. Nothing changes when a cooldown covers the failure.
    fn count(&self, target: &TargetId, started: Instant, now: Instant) {
        let mut records = self.lock();
        let covered = |cooldown: Cooldown| cooldown.covers(started, now);
        if records.last(target).is_some_and(covered) {
            return;
        }
        records.count(
            target,
            now,
            self.failure_threshold,
            self.failure_cooldown,
            self.max_cooldown,
        );
    }

    /// The records. A thread that panicked while it held the lock left them
    /// in a state every method can go on from, so the lock is taken all the
    /// same.
    fn lock(&self) -> MutexGuard<'_, Records> {
        self.records.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
