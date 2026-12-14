//! The health tracker: failures in a row, the doubling of their cooldown and
//! what a success clears.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_health_common;
mod routing_kinds;

use std::time::Duration;

use routing_health_common::{
    AUTH, Effect, FIRST, LONGEST, QUOTA, TICK, config, cooling, error, fail, failures, one, target,
    timeout, tracker,
};
use speakmux_core::config::HealthConfig;
use speakmux_core::routing::health::{Cause, HealthTracker, State};
use speakmux_core::speech::{ErrorKind, ProviderError};
use tokio::time::Instant;

#[test]
fn the_failure_cooldown_starts_only_at_the_threshold() {
    let start = Instant::now();
    let tracker = tracker();

    fail(&tracker, &one(), 2, start);
    assert_eq!(tracker.state(&one(), start), State::Available);

    let third = start + Duration::from_secs(5);
    fail(&tracker, &one(), 1, third);
    assert_eq!(
        tracker.state(&one(), third),
        cooling(third + FIRST, Cause::Failures)
    );
    assert_eq!(tracker.state(&one(), third + FIRST), State::Available);
}

#[test]
fn a_threshold_of_one_cools_down_on_the_first_failure() {
    let start = Instant::now();
    let tracker = HealthTracker::new(&HealthConfig {
        failure_threshold: 1,
        ..config()
    });

    fail(&tracker, &one(), 1, start);

    assert_eq!(
        tracker.state(&one(), start),
        cooling(start + FIRST, Cause::Failures)
    );
}

#[test]
fn the_first_failure_after_a_cooldown_starts_it_again_doubled_up_to_the_longest() {
    let tracker = tracker();
    let mut now = Instant::now();
    fail(&tracker, &one(), 3, now);
    now += FIRST;
    assert_eq!(tracker.state(&one(), now), State::Available);

    // 10 s doubles to 20 s, then to 40 s, which is held to 35 s from then on.
    for length in [Duration::from_secs(20), LONGEST, LONGEST, LONGEST] {
        fail(&tracker, &one(), 1, now);
        assert_eq!(
            tracker.state(&one(), now),
            cooling(now + length, Cause::Failures)
        );
        now += length;
        assert_eq!(tracker.state(&one(), now), State::Available);
    }
}

#[test]
fn a_cooldown_that_ended_long_ago_still_doubles_without_a_success() {
    let tracker = tracker();
    let start = Instant::now();
    fail(&tracker, &one(), 3, start);
    let later = start + Duration::from_secs(86_400);

    fail(&tracker, &one(), 1, later);

    assert_eq!(
        tracker.state(&one(), later),
        cooling(later + Duration::from_secs(20), Cause::Failures)
    );
}

#[test]
fn a_success_clears_the_failure_count() {
    let start = Instant::now();
    let tracker = tracker();

    fail(&tracker, &one(), 2, start);
    tracker.record_success(&one(), start, start);
    fail(&tracker, &one(), 2, start);
    assert_eq!(tracker.state(&one(), start), State::Available);

    fail(&tracker, &one(), 1, start);
    assert_eq!(
        tracker.state(&one(), start),
        cooling(start + FIRST, Cause::Failures)
    );
}

#[test]
fn a_success_clears_the_doubling() {
    let tracker = tracker();
    let mut now = Instant::now();
    fail(&tracker, &one(), 3, now);
    now += FIRST;
    fail(&tracker, &one(), 1, now);
    now += Duration::from_secs(20);

    tracker.record_success(&one(), now, now);

    fail(&tracker, &one(), 2, now);
    assert_eq!(tracker.state(&one(), now), State::Available);
    fail(&tracker, &one(), 1, now);
    assert_eq!(
        tracker.state(&one(), now),
        cooling(now + FIRST, Cause::Failures)
    );
}

#[test]
fn a_success_ends_a_running_cooldown_whatever_started_it() {
    let start = Instant::now();
    let rejected = error(ErrorKind::Auth);
    let limited = error(ErrorKind::Quota).with_retry_after(Duration::from_secs(30));
    let cases = [
        (vec![rejected], cooling(start + AUTH, Cause::Auth)),
        (
            vec![error(ErrorKind::Quota)],
            cooling(start + QUOTA, Cause::Quota),
        ),
        (
            vec![limited],
            cooling(start + Duration::from_secs(30), Cause::Quota),
        ),
        (
            vec![timeout(), timeout(), timeout()],
            cooling(start + FIRST, Cause::Failures),
        ),
    ];
    for (failures, cooling_down) in cases {
        let tracker = tracker();
        for failure in &failures {
            tracker.record_failure(&one(), failure, start, start);
        }
        assert_eq!(tracker.state(&one(), start + TICK), cooling_down);

        tracker.record_success(&one(), start + TICK, start + TICK);

        assert_eq!(tracker.state(&one(), start), State::Available);
        assert_eq!(tracker.state(&one(), start + TICK), State::Available);
    }
}

#[test]
fn after_a_success_during_a_cooldown_failures_start_from_nothing() {
    let tracker = tracker();
    let mut now = Instant::now();
    // A first cooldown, and a second one that is doubled and still runs.
    fail(&tracker, &one(), 3, now);
    now += FIRST;
    fail(&tracker, &one(), 1, now);
    assert_eq!(
        tracker.state(&one(), now),
        cooling(now + Duration::from_secs(20), Cause::Failures)
    );
    now += TICK;

    tracker.record_success(&one(), now, now);
    assert_eq!(tracker.state(&one(), now), State::Available);

    // The threshold is needed again, and the cooldown has its first length.
    fail(&tracker, &one(), 2, now);
    assert_eq!(tracker.state(&one(), now), State::Available);
    fail(&tracker, &one(), 1, now);
    assert_eq!(
        tracker.state(&one(), now),
        cooling(now + FIRST, Cause::Failures)
    );
}

#[test]
fn a_success_of_one_target_does_not_end_the_cooldown_of_another() {
    let start = Instant::now();
    let tracker = tracker();
    let other_key = target("first", 1, "model-a");
    tracker.record_failure(&one(), &error(ErrorKind::Auth), start, start);
    tracker.record_failure(&other_key, &error(ErrorKind::Quota), start, start);

    tracker.record_success(&other_key, start + TICK, start + TICK);

    assert_eq!(tracker.state(&other_key, start), State::Available);
    assert_eq!(
        tracker.state(&one(), start),
        cooling(start + AUTH, Cause::Auth)
    );
}

#[test]
fn an_error_that_is_not_the_providers_fault_neither_counts_nor_clears() {
    let start = Instant::now();
    let harmless: Vec<ProviderError> = failures()
        .into_iter()
        .filter(|(_, effect)| *effect == Effect::Nothing)
        .map(|(failure, _)| failure)
        .collect();
    // Three rows for each of the six kinds that never count, and the three
    // rows of `Upstream` with a status below 500.
    assert_eq!(harmless.len(), 6 * 3 + 3);
    let tracker = tracker();

    for _ in 0..50 {
        for failure in &harmless {
            tracker.record_failure(&one(), failure, start, start);
        }
    }
    assert_eq!(tracker.state(&one(), start), State::Available);
    assert_eq!(tracker.tracked(), 0);

    // Two failures that count, any number that do not, and the third still
    // reaches the threshold.
    fail(&tracker, &one(), 2, start);
    for failure in &harmless {
        tracker.record_failure(&one(), failure, start, start);
    }
    assert_eq!(tracker.state(&one(), start), State::Available);
    fail(&tracker, &one(), 1, start);
    assert_eq!(
        tracker.state(&one(), start),
        cooling(start + FIRST, Cause::Failures)
    );

    // After the cooldown they do not start it again, and the doubling stays.
    let after = start + FIRST;
    for failure in &harmless {
        tracker.record_failure(&one(), failure, after, after);
    }
    assert_eq!(tracker.state(&one(), after), State::Available);
    fail(&tracker, &one(), 1, after);
    assert_eq!(
        tracker.state(&one(), after),
        cooling(after + Duration::from_secs(20), Cause::Failures)
    );
}

#[test]
fn a_quota_or_auth_error_leaves_the_failure_count_alone() {
    for (kind, length) in [(ErrorKind::Quota, QUOTA), (ErrorKind::Auth, AUTH)] {
        let start = Instant::now();
        let tracker = tracker();
        fail(&tracker, &one(), 2, start);

        tracker.record_failure(&one(), &error(kind), start, start);
        let after = start + length;
        assert_eq!(tracker.state(&one(), after), State::Available);

        fail(&tracker, &one(), 1, after);
        assert_eq!(
            tracker.state(&one(), after),
            cooling(after + FIRST, Cause::Failures)
        );
    }
}

#[test]
fn the_largest_values_do_not_overflow() {
    let tracker = HealthTracker::new(&HealthConfig {
        enabled: true,
        quota_cooldown_ms: u64::MAX,
        auth_cooldown_ms: u64::MAX,
        failure_threshold: u32::MAX,
        failure_cooldown_ms: 1,
        max_cooldown_ms: u64::MAX,
    });
    let mut now = Instant::now();
    fail(&tracker, &one(), 10, now);
    assert_eq!(tracker.state(&one(), now), State::Available);

    let tracker = HealthTracker::new(&HealthConfig {
        failure_threshold: 1,
        failure_cooldown_ms: 1,
        max_cooldown_ms: u64::MAX,
        ..config()
    });
    let mut last = Duration::ZERO;
    // More repeats than a 32-bit factor holds: the cooldown stops growing at
    // the longest one and nothing wraps round to a short one.
    for _ in 0..40 {
        fail(&tracker, &one(), 1, now);
        let State::CoolingDown { until, cause } = tracker.state(&one(), now) else {
            panic!("no cooldown after a failure");
        };
        assert_eq!(cause, Cause::Failures);
        let length = until.duration_since(now);
        assert!(length >= last, "{length:?} after {last:?}");
        last = length;
        now = until;
    }
    assert_eq!(last, Duration::from_millis(u64::MAX));
}
