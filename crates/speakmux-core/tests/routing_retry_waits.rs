//! The retry policy: the computed wait, its random part, its limits and the
//! time left. No test waits; the random part of a wait is a fixed fraction.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_retry_common;

use std::time::Duration;

use routing_retry_common::{Counting, FULL, PLENTY, config, error, millis, policy, timeout};
use speakmux_core::config::{MAX_MILLIS, RetryConfig};
use speakmux_core::routing::retry::RetryPolicy;
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::speech::ErrorKind;

#[test]
fn a_computed_wait_must_end_before_the_time_left_does() {
    let policy = policy(10);
    let wait = Duration::from_millis(400);
    let tick = Duration::from_nanos(1);

    assert_eq!(policy.next_wait(3, &timeout(), PLENTY, &FULL), Some(wait));
    assert_eq!(
        policy.next_wait(3, &timeout(), wait + tick, &FULL),
        Some(wait)
    );
    // A wait that ends with the time left leaves the retry no time to run.
    assert_eq!(policy.next_wait(3, &timeout(), wait, &FULL), None);
    assert_eq!(policy.next_wait(3, &timeout(), wait - tick, &FULL), None);
    assert_eq!(policy.next_wait(3, &timeout(), Duration::ZERO, &FULL), None);

    // The random part decides: half of the wait fits where the whole does not.
    let half = FixedJitter(0.5);
    assert_eq!(
        policy.next_wait(3, &timeout(), Duration::from_millis(201), &half),
        millis(200)
    );
    assert_eq!(
        policy.next_wait(3, &timeout(), Duration::from_millis(200), &half),
        None
    );
}

#[test]
fn a_wait_of_nothing_still_needs_time_left() {
    let policy = policy(10);
    let none = FixedJitter(0.0);

    assert_eq!(
        policy.next_wait(1, &timeout(), Duration::from_nanos(1), &none),
        Some(Duration::ZERO)
    );
    assert_eq!(policy.next_wait(1, &timeout(), Duration::ZERO, &none), None);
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
