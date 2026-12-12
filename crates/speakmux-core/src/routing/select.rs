//! The selector: the order in which the targets of one step are tried.
//!
//! | Strategy | Order |
//! | --- | --- |
//! | `ordered` | As written |
//! | `round_robin` | As written, starting one place further on each call |
//! | `latency` | Targets never measured first, as written; then the measured ones, fastest first |
//!
//! The selector sets the order and nothing more. It does not call a target,
//! skip one or limit how many are tried, and it reads no clock: the caller
//! measures a call and passes the time in.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::atomic::{self, AtomicUsize};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::target::TargetId;
use super::time::Jitter;
use crate::config::{LatencyConfig, MAX_MILLIS, Strategy};

/// The longest time a call is recorded with: the longest time a deadline of
/// the configuration can be. A longer one is a mistake of the caller, and
/// held to this it cannot keep a target at the end for good.
const LONGEST_SAMPLE: Duration = Duration::from_millis(MAX_MILLIS);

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
/// `weight × time + (1 - weight) × average`. A target without an average
/// comes before every target with one, so that each gets measured. Targets
/// with equal averages stay in written order.
///
/// One call of [`order`](Self::order) in `explore_one_in` gives round-robin
/// order, so that a target that became faster is tried and noticed. The
/// jitter decides which call: the call explores when the fraction it draws
/// is below `1 / explore_one_in`. A test forces either branch with a fixed
/// jitter. With `explore_one_in` at 1 every call explores and the jitter is
/// not asked.
///
/// The selector holds one number per target that was measured. Targets come
/// from the configuration, so the memory is bounded by the configuration
/// and does not grow with the number of requests. `ordered` and
/// `round_robin` keep no number at all.
#[derive(Debug)]
pub struct Selector {
    strategy: Strategy,
    weight: f64,
    explore_one_in: u32,
    /// How many round-robin orders were given.
    turn: AtomicUsize,
    /// The moving average of each measured target, in seconds.
    averages: Mutex<HashMap<TargetId, f64>>,
}

impl Selector {
    /// A selector for `strategy` that has measured nothing, with the values
    /// of `latency`. Only the `latency` strategy reads them.
    ///
    /// The configuration keeps `weight` above 0 and at most 1. A weight
    /// outside that range is held to it, and one that is not a number counts
    /// as 1, so that an average is always a time between the shortest and
    /// the longest one recorded.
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
            explore_one_in: latency.explore_one_in,
            turn: AtomicUsize::new(0),
            averages: Mutex::new(HashMap::new()),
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
    /// An empty list does not move the start on. The count of orders starts
    /// again from zero when it has passed the largest `usize`; nothing
    /// overflows.
    #[must_use]
    pub fn order(&self, targets: &[TargetId], jitter: &dyn Jitter) -> Vec<usize> {
        if targets.is_empty() {
            return Vec::new();
        }
        match self.strategy {
            Strategy::Ordered => (0..targets.len()).collect(),
            Strategy::RoundRobin => self.round_robin(targets.len()),
            Strategy::Latency if self.explores(jitter) => self.round_robin(targets.len()),
            Strategy::Latency => self.fastest_first(targets),
        }
    }

    /// Records that a call to `target` succeeded and took `latency`, the
    /// time of the whole call.
    ///
    /// Only the `latency` strategy keeps it; with `ordered` and
    /// `round_robin` this does nothing. A time longer than the longest
    /// deadline the configuration allows is recorded as that deadline.
    pub fn record(&self, target: &TargetId, latency: Duration) {
        match self.strategy {
            Strategy::Ordered | Strategy::RoundRobin => {}
            Strategy::Latency => {
                let sample = latency.min(LONGEST_SAMPLE).as_secs_f64();
                let mut averages = self.lock();
                match averages.get_mut(target) {
                    Some(average) => {
                        *average = self.weight * sample + (1.0 - self.weight) * *average;
                    }
                    None => {
                        averages.insert(target.clone(), sample);
                    }
                }
            }
        }
    }

    /// How many targets the selector holds an average for. It is 0 unless
    /// the strategy is `latency`, and never more than the number of targets
    /// that were measured, however many calls were recorded.
    #[must_use]
    pub fn measured(&self) -> usize {
        self.lock().len()
    }

    /// The places of a list of `count` targets, which is not empty, starting
    /// one place after the round-robin order before this one.
    fn round_robin(&self, count: usize) -> Vec<usize> {
        // An atomic counter wraps round at its largest value.
        let start = self.turn.fetch_add(1, atomic::Ordering::Relaxed) % count;
        (start..count).chain(0..start).collect()
    }

    /// Whether this call of the `latency` strategy uses round-robin order.
    fn explores(&self, jitter: &dyn Jitter) -> bool {
        self.explore_one_in <= 1 || jitter.fraction() < 1.0 / f64::from(self.explore_one_in)
    }

    /// The places of `targets`: the ones without an average first, then the
    /// others by rising average. Equal ones stay in written order.
    fn fastest_first(&self, targets: &[TargetId]) -> Vec<usize> {
        let mut placed: Vec<(usize, Option<f64>)> = {
            let averages = self.lock();
            targets
                .iter()
                .enumerate()
                .map(|(place, target)| (place, averages.get(target).copied()))
                .collect()
        };
        // The sort keeps equal places in their order, and the comparison of
        // two averages is total, so no value can upset it.
        placed.sort_by(|(_, a), (_, b)| match (a, b) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(a), Some(b)) => a.total_cmp(b),
        });
        placed.into_iter().map(|(place, _)| place).collect()
    }

    /// The averages. A thread that panicked while it held the lock left them
    /// in a state every method can go on from, so the lock is taken all the
    /// same.
    fn lock(&self) -> MutexGuard<'_, HashMap<TargetId, f64>> {
        self.averages.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
