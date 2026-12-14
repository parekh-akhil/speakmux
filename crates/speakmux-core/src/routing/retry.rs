//! The retry policy: whether a target that failed is called again for the
//! same request, and how long to wait first.
//!
//! The policy decides and nothing more. It does not wait, call a provider or
//! keep anything between calls; the caller does the waiting.

use std::time::Duration;

use super::time::Jitter;
use crate::config::RetryConfig;
use crate::speech::{ErrorKind, ProviderError};

/// The retry rule of one chain, built from its `[retry]` section.
///
/// It copies the values it needs, so it does not borrow the configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    enabled: bool,
    max_attempts: u32,
    base_delay: Duration,
    max_delay: Duration,
    honor_retry_after: bool,
}

impl RetryPolicy {
    /// The policy that `config` describes.
    #[must_use]
    pub fn new(config: &RetryConfig) -> Self {
        Self {
            enabled: config.enabled,
            max_attempts: config.max_attempts,
            base_delay: config.base_delay(),
            max_delay: config.max_delay(),
            honor_retry_after: config.honor_retry_after,
        }
    }

    /// How long to wait before calling the same target again, or `None` when
    /// it must not be called again for this request.
    ///
    /// `attempts_made` is how many calls the target has had for this request,
    /// the one that failed with `error` included. It is at least 1 when a
    /// call has failed; 0 is taken as 1. `time_left` is the time until the
    /// nearest deadline.
    ///
    /// The answer is `None` when:
    ///
    /// - the policy is disabled; `jitter` is then not asked;
    /// - `attempts_made` has reached `max_attempts`;
    /// - `error` is not retryable ([`ProviderError::is_retryable`]);
    /// - `error` is a quota error and no wait from the provider is used,
    ///   because the provider gave none or `honor_retry_after` is off;
    /// - the provider asked for a wait longer than `max_delay` and
    ///   `honor_retry_after` is on. A caller is not kept waiting that long
    ///   where another target could answer; the chain moves on, and the
    ///   health tracker sets the target aside for the time the provider
    ///   asked. No computed wait is used in its place, and `jitter` is not
    ///   asked;
    /// - the wait is not shorter than `time_left`. A retry needs time to run
    ///   after its wait, so a wait that ends with the time left is no retry,
    ///   and with no time left there is none even after a wait of nothing.
    ///
    /// Otherwise the wait is the one the provider asked for, when it gave one
    /// of at most `max_delay` and `honor_retry_after` is on. It is used as
    /// given: it may be zero, and it has no random part. In every other case
    /// the wait is a fraction, taken from `jitter`, of `base_delay` doubled
    /// once for each attempt after the first and held to `max_delay`. A
    /// fraction below 0 counts as 0, and one above 1 or not a number counts
    /// as 1. So no wait is ever longer than `max_delay`. Parts of a
    /// nanosecond are dropped.
    ///
    /// No value of `attempts_made`, and no delay, makes the arithmetic
    /// overflow.
    #[must_use]
    pub fn next_wait(
        &self,
        attempts_made: u32,
        error: &ProviderError,
        time_left: Duration,
        jitter: &dyn Jitter,
    ) -> Option<Duration> {
        if !self.enabled || attempts_made >= self.max_attempts || !error.is_retryable() {
            return None;
        }
        let asked = error.retry_after().filter(|_| self.honor_retry_after);
        let wait = match (asked, error.kind()) {
            (Some(asked), _) if asked > self.max_delay => return None,
            (Some(asked), _) => asked,
            (None, ErrorKind::Quota) => return None,
            (None, _) => fraction_of(self.longest_wait(attempts_made), jitter.fraction()),
        };
        (wait < time_left).then_some(wait)
    }

    /// The longest computed wait after `attempts_made` calls: `base_delay`
    /// doubled once for each call after the first, held to `max_delay`.
    fn longest_wait(&self, attempts_made: u32) -> Duration {
        let doublings = attempts_made.saturating_sub(1);
        1_u32
            .checked_shl(doublings)
            .map_or(Duration::MAX, |factor| {
                self.base_delay.saturating_mul(factor)
            })
            .min(self.max_delay)
    }
}

/// `fraction` of `longest`, with `fraction` held to the range from 0 to 1 and
/// a value that is not a number taken as 1.
fn fraction_of(longest: Duration, fraction: f64) -> Duration {
    let fraction = if fraction.is_nan() {
        1.0
    } else {
        fraction.clamp(0.0, 1.0)
    };
    // A conversion from a float to a whole number stops at the largest whole
    // number, so a duration too long for it becomes shorter and not wrong.
    let nanos = (longest.as_nanos() as f64 * fraction) as u64;
    Duration::from_nanos(nanos).min(longest)
}
