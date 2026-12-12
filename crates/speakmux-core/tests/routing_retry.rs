//! The retry policy: when a failed target is called again and how long the
//! wait is. No test waits; the random part of a wait is a fixed fraction.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use speakmux_core::config::{MAX_MILLIS, RetryConfig};
use speakmux_core::routing::retry::RetryPolicy;
use speakmux_core::routing::time::{FixedJitter, Jitter};
use speakmux_core::speech::{ErrorKind, ProviderError};

/// The whole of the computed wait.
const FULL: FixedJitter = FixedJitter(1.0);

/// More time than any wait of these tests.
const PLENTY: Duration = Duration::from_hours(48);

/// A jitter that counts how often it is asked.
struct Counting {
    asked: AtomicU32,
}

impl Counting {
    fn new() -> Self {
        Self {
            asked: AtomicU32::new(0),
        }
    }

    fn asked(&self) -> u32 {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Jitter for Counting {
    fn fraction(&self) -> f64 {
        self.asked.fetch_add(1, Ordering::SeqCst);
        1.0
    }
}

/// A policy with waits of 100 ms doubling up to 1 s, and `max_attempts`
/// calls for one target.
fn policy(max_attempts: u32) -> RetryPolicy {
    RetryPolicy::new(&config(max_attempts))
}

fn config(max_attempts: u32) -> RetryConfig {
    RetryConfig {
        enabled: true,
        max_attempts,
        base_delay_ms: 100,
        max_delay_ms: 1_000,
        honor_retry_after: true,
    }
}

fn error(kind: ErrorKind) -> ProviderError {
    ProviderError::new(kind, "upstream said no")
}

fn timeout() -> ProviderError {
    error(ErrorKind::Timeout)
}

fn millis(value: u64) -> Option<Duration> {
    Some(Duration::from_millis(value))
}

#[test]
fn a_disabled_policy_never_retries_and_never_asks_the_jitter() {
    let off = RetryPolicy::new(&RetryConfig {
        enabled: false,
        ..config(10)
    });
    let jitter = Counting::new();
    let asked_to_wait = error(ErrorKind::Quota).with_retry_after(Duration::from_millis(1));

    for failure in [timeout(), error(ErrorKind::Transport), asked_to_wait] {
        for attempts_made in [0, 1, 2, 9] {
            assert_eq!(
                off.next_wait(attempts_made, &failure, PLENTY, &jitter),
                None
            );
        }
    }
    assert_eq!(jitter.asked(), 0);
}

#[test]
fn the_default_policy_waits_up_to_the_configured_base_delay() {
    let defaults = RetryConfig::default();
    let policy = RetryPolicy::new(&defaults);

    assert_eq!(
        policy.next_wait(1, &timeout(), PLENTY, &FULL),
        Some(defaults.base_delay())
    );
}

#[test]
fn no_retry_once_the_target_had_its_attempts() {
    let policy = policy(3);

    assert_eq!(policy.next_wait(1, &timeout(), PLENTY, &FULL), millis(100));
    assert_eq!(policy.next_wait(2, &timeout(), PLENTY, &FULL), millis(200));
    assert_eq!(policy.next_wait(3, &timeout(), PLENTY, &FULL), None);
    assert_eq!(policy.next_wait(4, &timeout(), PLENTY, &FULL), None);
    assert_eq!(policy.next_wait(u32::MAX, &timeout(), PLENTY, &FULL), None);

    let once = self::policy(1);
    assert_eq!(once.next_wait(1, &timeout(), PLENTY, &FULL), None);
}

#[test]
fn an_error_that_is_not_retryable_is_not_retried() {
    let policy = policy(10);
    let asked_to_wait = error(ErrorKind::Auth).with_retry_after(Duration::from_millis(1));
    let not_retryable = [
        error(ErrorKind::Auth),
        error(ErrorKind::UnsupportedCapability),
        error(ErrorKind::UnsupportedLanguage),
        error(ErrorKind::UnsupportedFormat),
        error(ErrorKind::InputTooLarge),
        error(ErrorKind::InvalidRequest),
        error(ErrorKind::InvalidResponse),
        error(ErrorKind::Upstream),
        error(ErrorKind::Upstream).with_status(400),
        error(ErrorKind::Upstream).with_status(499),
        asked_to_wait,
    ];
    for failure in not_retryable {
        assert!(!failure.is_retryable());
        assert_eq!(policy.next_wait(1, &failure, PLENTY, &FULL), None);
    }
}

#[test]
fn a_retryable_error_is_retried_after_the_computed_wait() {
    let policy = policy(10);
    let retryable = [
        timeout(),
        error(ErrorKind::Transport),
        error(ErrorKind::Upstream).with_status(500),
        error(ErrorKind::Upstream).with_status(503),
    ];
    for failure in retryable {
        assert_eq!(policy.next_wait(1, &failure, PLENTY, &FULL), millis(100));
    }
}

#[test]
fn a_quota_error_without_a_wait_from_the_provider_is_not_retried() {
    let policy = policy(10);
    let jitter = Counting::new();

    let quota = error(ErrorKind::Quota);
    assert!(quota.is_retryable());
    assert_eq!(policy.next_wait(1, &quota, PLENTY, &jitter), None);

    let payment_required = error(ErrorKind::Quota).with_status(402);
    assert_eq!(
        policy.next_wait(1, &payment_required, PLENTY, &jitter),
        None
    );
    assert_eq!(jitter.asked(), 0);
}

#[test]
fn the_wait_the_provider_asked_for_replaces_the_computed_one() {
    let policy = policy(10);
    let jitter = Counting::new();
    let asked = Duration::from_millis(7_300);

    let quota = error(ErrorKind::Quota).with_retry_after(asked);
    assert_eq!(policy.next_wait(1, &quota, PLENTY, &jitter), Some(asked));

    let unavailable = error(ErrorKind::Upstream)
        .with_status(503)
        .with_retry_after(asked);
    assert_eq!(
        policy.next_wait(4, &unavailable, PLENTY, &jitter),
        Some(asked)
    );
    assert_eq!(jitter.asked(), 0, "a given wait has no random part");
}

#[test]
fn a_wait_from_the_provider_may_be_zero_and_is_never_used_past_the_time_left() {
    let policy = policy(10);
    let left = Duration::from_secs(5);
    let quota = |wait| error(ErrorKind::Quota).with_retry_after(wait);

    assert_eq!(
        policy.next_wait(1, &quota(Duration::ZERO), left, &FULL),
        Some(Duration::ZERO)
    );
    assert_eq!(
        policy.next_wait(1, &quota(Duration::ZERO), Duration::ZERO, &FULL),
        Some(Duration::ZERO)
    );
    assert_eq!(policy.next_wait(1, &quota(left), left, &FULL), Some(left));

    let just_over = left + Duration::from_nanos(1);
    assert_eq!(policy.next_wait(1, &quota(just_over), left, &FULL), None);
    assert_eq!(
        policy.next_wait(1, &quota(Duration::MAX), left, &FULL),
        None
    );
    let timeout = timeout().with_retry_after(Duration::MAX);
    assert_eq!(policy.next_wait(1, &timeout, left, &FULL), None);
}

#[test]
fn a_computed_wait_that_does_not_fit_in_the_time_left_is_no_retry() {
    let policy = policy(10);
    let wait = Duration::from_millis(400);

    assert_eq!(policy.next_wait(3, &timeout(), PLENTY, &FULL), Some(wait));
    assert_eq!(policy.next_wait(3, &timeout(), wait, &FULL), Some(wait));
    assert_eq!(
        policy.next_wait(3, &timeout(), wait - Duration::from_nanos(1), &FULL),
        None
    );
    assert_eq!(policy.next_wait(3, &timeout(), Duration::ZERO, &FULL), None);

    // The random part decides: half of the wait fits where the whole does not.
    let half = FixedJitter(0.5);
    assert_eq!(
        policy.next_wait(3, &timeout(), Duration::from_millis(200), &half),
        millis(200)
    );
}

#[test]
fn the_wait_doubles_with_each_attempt_and_stops_at_the_longest() {
    let policy = policy(1_000);

    let waits: Vec<_> = (1..=7)
        .map(|attempts_made| policy.next_wait(attempts_made, &timeout(), PLENTY, &FULL))
        .collect();

    assert_eq!(waits, [100, 200, 400, 800, 1_000, 1_000, 1_000].map(millis));
}

#[test]
fn the_jitter_takes_a_fraction_of_the_computed_wait() {
    let policy = policy(10);
    let cases = [(0.0, 0), (0.25, 100), (0.5, 200), (0.75, 300), (1.0, 400)];
    for (fraction, expected) in cases {
        let jitter = FixedJitter(fraction);
        assert_eq!(
            policy.next_wait(3, &timeout(), PLENTY, &jitter),
            millis(expected),
            "{fraction}"
        );
    }

    let jitter = Counting::new();
    assert_eq!(
        policy.next_wait(3, &timeout(), PLENTY, &jitter),
        millis(400)
    );
    assert_eq!(jitter.asked(), 1, "one random value for one wait");
}

#[test]
fn a_fraction_outside_zero_to_one_cannot_lengthen_or_break_the_wait() {
    let policy = policy(10);
    let cases = [
        (2.0, 400),
        (f64::INFINITY, 400),
        (f64::NAN, 400),
        (-0.5, 0),
        (f64::NEG_INFINITY, 0),
    ];
    for (fraction, expected) in cases {
        let jitter = FixedJitter(fraction);
        assert_eq!(
            policy.next_wait(3, &timeout(), PLENTY, &jitter),
            millis(expected),
            "{fraction}"
        );
    }
}

#[test]
fn a_huge_attempt_number_and_the_longest_delays_do_not_overflow() {
    let longest = Duration::from_millis(MAX_MILLIS);
    let policy = RetryPolicy::new(&RetryConfig {
        enabled: true,
        max_attempts: u32::MAX,
        base_delay_ms: MAX_MILLIS,
        max_delay_ms: MAX_MILLIS,
        honor_retry_after: true,
    });
    for attempts_made in [1, 2, 31, 32, 33, 34, 63, 64, 65, 1_000_000, u32::MAX - 1] {
        assert_eq!(
            policy.next_wait(attempts_made, &timeout(), Duration::MAX, &FULL),
            Some(longest),
            "{attempts_made}"
        );
    }
    assert_eq!(
        policy.next_wait(u32::MAX, &timeout(), Duration::MAX, &FULL),
        None
    );

    let from_one = RetryPolicy::new(&RetryConfig {
        base_delay_ms: 1,
        max_delay_ms: MAX_MILLIS,
        ..config(u32::MAX)
    });
    assert_eq!(
        from_one.next_wait(27, &timeout(), Duration::MAX, &FULL),
        millis(1 << 26)
    );
    assert_eq!(
        from_one.next_wait(28, &timeout(), Duration::MAX, &FULL),
        Some(longest)
    );
    assert_eq!(
        from_one.next_wait(u32::MAX - 1, &timeout(), Duration::MAX, &FULL),
        Some(longest)
    );
}

#[test]
fn delays_beyond_what_a_file_may_hold_do_not_overflow_either() {
    let policy = RetryPolicy::new(&RetryConfig {
        base_delay_ms: u64::MAX,
        max_delay_ms: u64::MAX,
        ..config(u32::MAX)
    });
    for attempts_made in [1, 2, 40, u32::MAX - 1] {
        let wait = policy
            .next_wait(attempts_made, &timeout(), Duration::MAX, &FULL)
            .unwrap();
        assert!(wait <= Duration::from_millis(u64::MAX), "{attempts_made}");
        assert!(wait > Duration::from_hours(24), "{attempts_made}");
    }
}

#[test]
fn a_base_delay_above_the_longest_delay_is_held_to_the_longest() {
    let policy = RetryPolicy::new(&RetryConfig {
        base_delay_ms: 5_000,
        max_delay_ms: 300,
        ..config(10)
    });

    assert_eq!(policy.next_wait(1, &timeout(), PLENTY, &FULL), millis(300));
}

#[test]
fn zero_attempts_made_counts_as_the_first() {
    let policy = policy(10);

    assert_eq!(policy.next_wait(0, &timeout(), PLENTY, &FULL), millis(100));
    assert_eq!(policy.next_wait(1, &timeout(), PLENTY, &FULL), millis(100));
    assert_eq!(
        policy.next_wait(0, &error(ErrorKind::Auth), PLENTY, &FULL),
        None
    );
}

#[test]
fn without_honor_retry_after_the_wait_is_computed_and_quota_is_not_retried() {
    let policy = RetryPolicy::new(&RetryConfig {
        honor_retry_after: false,
        ..config(10)
    });
    let asked = Duration::from_secs(30);

    let unavailable = error(ErrorKind::Upstream)
        .with_status(503)
        .with_retry_after(asked);
    assert_eq!(
        policy.next_wait(2, &unavailable, PLENTY, &FULL),
        millis(200)
    );
    // The provider's wait is ignored, so it cannot rule a retry out either.
    assert_eq!(
        policy.next_wait(2, &unavailable, Duration::from_secs(1), &FULL),
        millis(200)
    );

    let jitter = Counting::new();
    let quota = error(ErrorKind::Quota).with_retry_after(asked);
    assert_eq!(policy.next_wait(1, &quota, PLENTY, &jitter), None);
    assert_eq!(
        policy.next_wait(1, &error(ErrorKind::Quota), PLENTY, &jitter),
        None
    );
    assert_eq!(jitter.asked(), 0);
}

#[test]
fn a_policy_copies_what_it_needs_from_the_configuration() {
    let policy = {
        let config = config(2);
        RetryPolicy::new(&config)
    };
    let copy = policy;

    assert_eq!(policy.next_wait(1, &timeout(), PLENTY, &FULL), millis(100));
    assert_eq!(copy, policy);
}
