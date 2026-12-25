//! The selector: the order in which the targets of one step are tried.
//!
//! | Strategy | Order |
//! | --- | --- |
//! | `ordered` | As written |
//! | `round_robin` | As written, starting one place further on each call |
//! | `latency` | Targets never called first, as written; then the measured ones, fastest first; then the ones that were called and have never answered, as written |
//!
//! The selector sets the order and nothing more. It does not call a target,
//! skip one or limit how many are tried, and it reads no clock: the caller
//! measures a call and passes the time in. It does not judge an error
//! either: the caller says whether a failure was the provider's fault.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::atomic::{self, AtomicUsize};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::target::TargetId;
use super::time::Jitter;
use crate::config::{LatencyConfig, MAX_MILLIS, MIN_EXPLORE_ONE_IN, Strategy};

/// The longest time a call is recorded with: the longest time a deadline of
/// the configuration can be. A longer one is a mistake of the caller, and
/// held to this it cannot keep a target at the end for good.
const LONGEST_SAMPLE: Duration = Duration::from_millis(MAX_MILLIS);

/// What the `latency` strategy knows of a target that was called. A target
/// that was never called has no such value: it is tried first, so that it
/// gets measured.
#[derive(Debug, Clone, Copy)]
enum Known {
    /// Answered at least once: the moving average of its calls, in seconds.
    Measured(f64),
    /// Called, and has never answered. It has no average, so there is
    /// nothing to compare: it is tried after every target that has one.
    Failed,
}

/// The place of a target among the three groups the `latency` strategy
/// tries in order: never called, measured, failed and never answered.
fn rank(known: Option<Known>) -> u8 {
    match known {
        None => 0,
        Some(Known::Measured(_)) => 1,
        Some(Known::Failed) => 2,
    }
}

/// Which of two targets is tried first. Two measured ones compare by their
/// averages; the comparison is total, so no value can upset a sort.
fn compare(one: Option<Known>, other: Option<Known>) -> Ordering {
    match (one, other) {
        (Some(Known::Measured(a)), Some(Known::Measured(b))) => a.total_cmp(&b),
        _ => rank(one).cmp(&rank(other)),
    }
}

/// What the time of a call is measured to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Timing {
    /// To the end of the answer.
    Whole,
    /// To the first sound of speech, or the first words of a transcript,
    /// that is sent on as it is made.
    First,
    /// To the open session of a live transcription.
    Opening,
}

/// The selectors of one list of targets: one for each [`Timing`], so that
/// the time to a first sound or an open session is never compared with that
/// of a whole answer. They share one turn, so a round robin spreads every
/// kind of request together.
#[derive(Debug)]
pub(super) struct Selectors {
    whole: Selector,
    first: Selector,
    opening: Selector,
}

impl Selectors {
    /// Selectors for `strategy`, as [`Selector::new`] makes one.
    pub(super) fn new(strategy: Strategy, latency: &LatencyConfig) -> Self {
        let whole = Selector::new(strategy, latency);
        Self {
            first: whole.beside(),
            opening: whole.beside(),
            whole,
        }
    }

    /// The one for calls of `timing`.
    pub(super) fn of(&self, timing: Timing) -> &Selector {
        match timing {
            Timing::Whole => &self.whole,
            Timing::First => &self.first,
            Timing::Opening => &self.opening,
        }
    }
}

/// The order of the targets of one step, by the step's strategy and the
/// `[latency]` section.
///
/// It is shared between the requests of a chain: every method takes `&self`,
/// and the selector is `Send` and `Sync`. Its lock is held only inside a
/// method.
///
/// One selector serves one list of targets: the targets of one step of one
/// chain. A chain is for speech to text or for text to speech and never for
/// both, so the times one selector keeps are of one kind, and the two kinds
/// are kept apart without the selector knowing which it serves. Where a
/// provider entry has a strategy among its credentials, the intended use is
/// one more selector for each provider of each step.
///
/// # The `latency` strategy
///
/// [`record`](Self::record) keeps one moving average for each target: the
/// first time is taken as it is, and each later one changes the average to
/// `weight × time + (1 - weight) × average`. A target that was never called
/// comes before every target with an average, so that each gets measured.
/// Targets with equal averages stay in written order.
///
/// [`record_failure`](Self::record_failure) is how the strategy learns from
/// a call that failed:
///
/// - A target that fails before it ever answered is no longer "never
///   called". It goes behind every measured target, in written order among
///   its like, until an answer gives it a first measurement. Otherwise a
///   target that never works would be tried first on every request.
/// - A failure that is the provider's fault changes the average like a call
///   that took the whole time of its step. So a target that is fast when
///   it answers and often times out does not keep a fast average.
/// - A failure never lowers an average. Where the average is already
///   longer than the whole time of the step, the failure counts as a call
///   of the average, and the average stays where it is.
/// - A failure never starts an average. A target without one has nothing a
///   failure could raise, and it is already tried last; the time it was
///   allowed is dropped, and its first answer is its first measurement,
///   taken as it is.
///
/// One call of [`order`](Self::order) in `explore_one_in` explores, so that
/// a target that became faster is tried and noticed: it puts first one of
/// the targets other than the one latency order would put first. The others
/// take that place in turn, in written order, one on each exploring call;
/// the rest follow in latency order. With two targets the slower one is
/// therefore first on one call in `explore_one_in`; with one target nothing
/// changes. The jitter decides which call explores: the one for which the
/// fraction it draws is below `1 / explore_one_in`. A test forces either
/// branch with a fixed jitter. The configuration refuses an
/// `explore_one_in` below [`MIN_EXPLORE_ONE_IN`]: with 1 every call would
/// explore and the fastest target would never be first. A lower value
/// built in code is held to that lowest one.
///
/// The selector holds one small value per target that was called. Targets
/// come from the configuration, so the memory is bounded by the
/// configuration and does not grow with the number of requests. `ordered`
/// and `round_robin` keep nothing at all, of answers or of failures.
#[derive(Debug)]
pub struct Selector {
    strategy: Strategy,
    weight: f64,
    explore_one_in: u32,
    /// How many round-robin orders were given, or how many calls explored.
    turn: Arc<AtomicUsize>,
    /// What is known of each target that was called. A target that is not
    /// here was never called.
    known: Mutex<HashMap<TargetId, Known>>,
}

impl Selector {
    /// A selector for `strategy` that has measured nothing, with the values
    /// of `latency`. Only the `latency` strategy reads them.
    ///
    /// The configuration keeps `weight` above 0 and at most 1. A weight
    /// outside that range is held to it, and one that is not a number counts
    /// as 1, so that an average is always a time between the shortest and
    /// the longest one recorded. An `explore_one_in` below
    /// [`MIN_EXPLORE_ONE_IN`] is held to it in the same way.
    #[must_use]
    pub fn new(strategy: Strategy, latency: &LatencyConfig) -> Self {
        let weight = if latency.weight.is_nan() {
            1.0
        } else {
            latency.weight.clamp(0.0, 1.0)
        };
        Self {
            strategy,
            weight,
            explore_one_in: latency.explore_one_in.max(MIN_EXPLORE_ONE_IN),
            turn: Arc::new(AtomicUsize::new(0)),
            known: Mutex::new(HashMap::new()),
        }
    }

    /// A selector with the same settings that has measured nothing and
    /// shares the turn of `self`: a round robin goes on from one to the
    /// other.
    fn beside(&self) -> Self {
        Self {
            strategy: self.strategy,
            weight: self.weight,
            explore_one_in: self.explore_one_in,
            turn: Arc::clone(&self.turn),
            known: Mutex::new(HashMap::new()),
        }
    }

    /// The order in which to try `targets`: places in `targets`, each
    /// exactly once. An empty list gives an empty order.
    ///
    /// `jitter` is asked only by the `latency` strategy, once for each call,
    /// to decide whether the call explores. A fraction that is not a number
    /// does not explore.
    ///
    /// A round-robin order starts one place after the one before it and goes
    /// round the list; calls from several threads each get their own start.
    /// An empty list does not move the start on, and an exploring call for a
    /// single target does not move the turn of the others on. The count of
    /// orders starts again from zero when it has passed the largest `usize`;
    /// nothing overflows.
    #[must_use]
    pub fn order(&self, targets: &[TargetId], jitter: &dyn Jitter) -> Vec<usize> {
        if targets.is_empty() {
            return Vec::new();
        }
        match self.strategy {
            Strategy::Ordered => (0..targets.len()).collect(),
            Strategy::RoundRobin => self.round_robin(targets.len()),
            Strategy::Latency => {
                let fastest_first = self.fastest_first(targets);
                if self.explores(jitter) {
                    self.another_first(fastest_first)
                } else {
                    fastest_first
                }
            }
        }
    }

    /// Records that a call to `target` succeeded and took `latency`, the
    /// time of the whole call.
    ///
    /// Only the `latency` strategy keeps it; with `ordered` and
    /// `round_robin` this does nothing. A time longer than the longest
    /// deadline the configuration allows is recorded as that deadline.
    pub fn record(&self, target: &TargetId, latency: Duration) {
        if self.strategy != Strategy::Latency {
            return;
        }
        let sample = seconds(latency);
        let mut known = self.lock();
        let average = match known.get(target) {
            Some(Known::Measured(average)) => self.mixed(*average, sample),
            Some(Known::Failed) | None => sample,
        };
        known.insert(target.clone(), Known::Measured(average));
    }

    /// Records that a call to `target` failed. `whole` is the whole time of
    /// the step the call was made in, and `providers_fault` says whether the
    /// failure shows the target to be slow or broken (a timeout, a
    /// connection that failed, an error of the provider's server) and not
    /// the request or the account to be at fault. The caller passes that
    /// in; the selector knows no error kind.
    ///
    /// A target that has never answered is marked as called and is from
    /// then on tried after every measured target. For a measured target, a
    /// failure that is the provider's fault changes the average like a call
    /// that took `whole`, held to the longest deadline the configuration
    /// allows, or like a call that took the average itself when that is
    /// longer: a failure never lowers an average, so a target cannot look
    /// faster for having failed. Any other failure leaves the average as it
    /// is.
    ///
    /// Only the `latency` strategy keeps anything; with `ordered` and
    /// `round_robin` this does nothing.
    pub fn record_failure(&self, target: &TargetId, whole: Duration, providers_fault: bool) {
        if self.strategy != Strategy::Latency {
            return;
        }
        let mut known = self.lock();
        let after = match known.get(target) {
            Some(Known::Measured(average)) if providers_fault => {
                Known::Measured(self.mixed(*average, seconds(whole).max(*average)))
            }
            Some(Known::Measured(_) | Known::Failed) => return,
            None => Known::Failed,
        };
        known.insert(target.clone(), after);
    }

    /// Records that the caller cut a call to `target` because the call's
    /// time was over. The call was given `had`, and `whole` is the whole
    /// time of the step it was made in.
    ///
    /// When `had` is no less than `whole`, the target had all the time of
    /// the step and did not answer: that is recorded like a failure that is
    /// the provider's fault ([`record_failure`](Self::record_failure)), and
    /// like it never lowers an average. A call that got what an
    /// earlier call of the step left over was cut for want of time. It says
    /// nothing about its target and changes nothing: no average, and a
    /// target that was never called still counts as never called.
    ///
    /// Only the `latency` strategy keeps anything; with `ordered` and
    /// `round_robin` this does nothing.
    pub fn record_cut(&self, target: &TargetId, had: Duration, whole: Duration) {
        if had >= whole {
            self.record_failure(target, whole, true);
        }
    }

    /// How many targets the selector holds an average for. It is 0 unless
    /// the strategy is `latency`, and never more than the number of targets
    /// that answered, however many calls were recorded.
    #[must_use]
    pub fn measured(&self) -> usize {
        let known = self.lock();
        let measured = known
            .values()
            .filter(|known| matches!(known, Known::Measured(_)));
        measured.count()
    }

    /// How many targets the selector holds anything for: the measured ones
    /// and the ones that failed and never answered. It is 0 unless the
    /// strategy is `latency`, and never more than the number of targets that
    /// were called.
    #[must_use]
    pub fn tracked(&self) -> usize {
        self.lock().len()
    }

    /// `average` after a call of `sample` seconds.
    fn mixed(&self, average: f64, sample: f64) -> f64 {
        self.weight * sample + (1.0 - self.weight) * average
    }

    /// The places of a list of `count` targets, which is not empty, starting
    /// one place after the round-robin order before this one.
    fn round_robin(&self, count: usize) -> Vec<usize> {
        // An atomic counter wraps round at its largest value.
        let start = self.turn.fetch_add(1, atomic::Ordering::Relaxed) % count;
        (start..count).chain(0..start).collect()
    }

    /// Whether this call of the `latency` strategy explores.
    fn explores(&self, jitter: &dyn Jitter) -> bool {
        jitter.fraction() < 1.0 / f64::from(self.explore_one_in)
    }

    /// The places of `targets` in latency order: by what is known of each,
    /// and by rising average among the measured ones. Equal ones stay in
    /// written order.
    fn fastest_first(&self, targets: &[TargetId]) -> Vec<usize> {
        let mut placed: Vec<(usize, Option<Known>)> = {
            let known = self.lock();
            let of = |target: &TargetId| known.get(target).copied();
            targets.iter().map(of).enumerate().collect()
        };
        // The sort keeps equal places in their order.
        placed.sort_by(|(_, a), (_, b)| compare(*a, *b));
        placed.into_iter().map(|(place, _)| place).collect()
    }

    /// The order of a call that explores, from `fastest_first`: one of the
    /// places after the first is moved to the front, and the rest keep their
    /// order. Which one goes round those places in written order, one step
    /// on each call. A single place is returned as it is.
    fn another_first(&self, fastest_first: Vec<usize>) -> Vec<usize> {
        let mut others: Vec<usize> = fastest_first.iter().skip(1).copied().collect();
        if others.is_empty() {
            return fastest_first;
        }
        others.sort_unstable();
        let turn = self.turn.fetch_add(1, atomic::Ordering::Relaxed) % others.len();
        let Some(chosen) = others.get(turn).copied() else {
            return fastest_first;
        };
        let rest = fastest_first.into_iter().filter(|place| *place != chosen);
        std::iter::once(chosen).chain(rest).collect()
    }

    /// What is known of the targets. A thread that panicked while it held
    /// the lock left it in a state every method can go on from, so the lock
    /// is taken all the same.
    fn lock(&self) -> MutexGuard<'_, HashMap<TargetId, Known>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `time` in seconds, held to the longest time a call is recorded with.
fn seconds(time: Duration) -> f64 {
    time.min(LONGEST_SAMPLE).as_secs_f64()
}
