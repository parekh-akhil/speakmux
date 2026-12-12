//! The health tracker: which failures start a cooldown, how long each one
//! lasts, and that a tracker that is off keeps nothing.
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
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

#[test]
fn a_target_never_seen_is_available() {
    let tracker = tracker();

    assert_eq!(tracker.state(&one(), Instant::now()), State::Available);
    assert_eq!(tracker.tracked(), 0);
}

#[test]
fn every_kind_of_failure_has_its_effect() {
    let start = Instant::now();
    for (failure, effect) in failures() {
        let tracker = tracker();
        let threshold = config().failure_threshold;

        tracker.record_failure(&one(), &failure, start, start);
        let after_one = tracker.state(&one(), start);
        for _ in 1..threshold {
            tracker.record_failure(&one(), &failure, start, start);
        }
        let after_all = tracker.state(&one(), start);

        let (expected_one, expected_all) = match effect {
            Effect::Quota => (cooling(start + QUOTA, Cause::Quota), None),
            Effect::Auth => (cooling(start + AUTH, Cause::Auth), None),
            Effect::Counts => (
                State::Available,
                Some(cooling(start + FIRST, Cause::Failures)),
            ),
            Effect::Nothing => (State::Available, Some(State::Available)),
        };
        assert_eq!(after_one, expected_one, "{failure:?}");
        assert_eq!(
            after_all,
            expected_all.unwrap_or(expected_one),
            "{failure:?}"
        );
    }
}

#[test]
fn a_cooldown_ends_at_exactly_its_time() {
    let start = Instant::now();
    let cases = [
        (error(ErrorKind::Quota), QUOTA, Cause::Quota),
        (error(ErrorKind::Auth), AUTH, Cause::Auth),
    ];
    for (failure, length, cause) in cases {
        let tracker = tracker();
        let until = start + length;

        tracker.record_failure(&one(), &failure, start, start);

        assert_eq!(tracker.state(&one(), start), cooling(until, cause));
        assert_eq!(tracker.state(&one(), until - TICK), cooling(until, cause));
        assert_eq!(tracker.state(&one(), until), State::Available);
        assert_eq!(tracker.state(&one(), until + AUTH), State::Available);
    }
}

#[test]
fn a_quota_cooldown_lasts_as_long_as_the_provider_asked() {
    let start = Instant::now();
    for asked in [Duration::from_secs(7), Duration::from_secs(34), LONGEST] {
        let tracker = tracker();
        let failure = error(ErrorKind::Quota).with_retry_after(asked);

        tracker.record_failure(&one(), &failure, start, start);

        assert_eq!(
            tracker.state(&one(), start),
            cooling(start + asked, Cause::Quota)
        );
    }
}

#[test]
fn a_wait_the_provider_asked_for_is_held_to_the_longest_cooldown() {
    let start = Instant::now();
    for asked in [LONGEST + TICK, Duration::from_secs(86_400), Duration::MAX] {
        let tracker = tracker();
        let failure = error(ErrorKind::Quota).with_retry_after(asked);

        tracker.record_failure(&one(), &failure, start, start);

        assert_eq!(
            tracker.state(&one(), start),
            cooling(start + LONGEST, Cause::Quota)
        );
    }
}

#[test]
fn a_wait_of_zero_from_the_provider_leaves_the_target_available() {
    let start = Instant::now();
    let tracker = tracker();
    let failure = error(ErrorKind::Quota).with_retry_after(Duration::ZERO);

    tracker.record_failure(&one(), &failure, start, start);

    assert_eq!(tracker.state(&one(), start), State::Available);
    assert_eq!(tracker.tracked(), 0, "no cooldown began, so none is kept");
}

/// A wait of zero is no cooldown, so it is not the start of one either:
/// failures of calls that began before it are counted as before.
#[test]
fn a_wait_of_zero_does_not_hide_the_failures_of_calls_that_began_before_it() {
    let start = Instant::now();
    let tracker = tracker();
    let failure = error(ErrorKind::Quota).with_retry_after(Duration::ZERO);
    let second = Duration::from_secs(1);
    fail(&tracker, &one(), 2, start);

    tracker.record_failure(&one(), &failure, start, start + second);
    // A call that began before the quota error and failed after it: the
    // third failure in a row.
    tracker.record_failure(&one(), &timeout(), start, start + second * 2);

    assert_eq!(
        tracker.state(&one(), start + second * 2),
        cooling(start + second * 2 + FIRST, Cause::Failures)
    );
}

#[test]
fn only_a_quota_error_uses_the_wait_the_provider_asked_for() {
    let start = Instant::now();
    let tracker = tracker();
    let asked = Duration::from_secs(3);

    tracker.record_failure(
        &one(),
        &error(ErrorKind::Auth).with_retry_after(asked),
        start,
        start,
    );
    let other = target("second", 0, "model-a");
    for _ in 0..3 {
        tracker.record_failure(&other, &timeout().with_retry_after(asked), start, start);
    }

    assert_eq!(
        tracker.state(&one(), start),
        cooling(start + AUTH, Cause::Auth)
    );
    assert_eq!(
        tracker.state(&other, start),
        cooling(start + FIRST, Cause::Failures)
    );
}

#[test]
fn the_configured_quota_and_auth_cooldowns_are_used_as_given() {
    // Both are longer than `max_cooldown_ms` in `config`, which holds only
    // the doubling and a wait the provider asked for.
    assert!(QUOTA > LONGEST && AUTH > LONGEST);
    let start = Instant::now();
    let tracker = tracker();
    let other = target("second", 0, "model-a");

    tracker.record_failure(&one(), &error(ErrorKind::Quota), start, start);
    tracker.record_failure(&other, &error(ErrorKind::Auth), start, start);

    assert_eq!(
        tracker.state(&one(), start),
        cooling(start + QUOTA, Cause::Quota)
    );
    assert_eq!(
        tracker.state(&other, start),
        cooling(start + AUTH, Cause::Auth)
    );
}

#[test]
fn the_defaults_of_the_configuration_are_what_a_default_tracker_uses() {
    let defaults = HealthConfig::default();
    let start = Instant::now();
    let tracker = HealthTracker::new(&defaults);
    let (quota, auth, failing) = (one(), target("b", 0, "m"), target("c", 0, "m"));

    tracker.record_failure(&quota, &error(ErrorKind::Quota), start, start);
    tracker.record_failure(&auth, &error(ErrorKind::Auth), start, start);
    fail(&tracker, &failing, defaults.failure_threshold - 1, start);
    assert_eq!(tracker.state(&failing, start), State::Available);
    fail(&tracker, &failing, 1, start);

    assert_eq!(
        tracker.state(&quota, start),
        cooling(start + defaults.quota_cooldown(), Cause::Quota)
    );
    assert_eq!(
        tracker.state(&auth, start),
        cooling(start + defaults.auth_cooldown(), Cause::Auth)
    );
    assert_eq!(
        tracker.state(&failing, start),
        cooling(start + defaults.failure_cooldown(), Cause::Failures)
    );
}

#[test]
fn keys_and_providers_do_not_affect_each_other() {
    let start = Instant::now();
    let tracker = tracker();
    let same_provider_other_key = target("first", 1, "model-a");
    let other_provider = target("second", 0, "model-a");

    tracker.record_failure(&one(), &error(ErrorKind::Auth), start, start);
    fail(&tracker, &same_provider_other_key, 2, start);
    tracker.record_success(&other_provider, start, start);

    assert_eq!(
        tracker.state(&one(), start),
        cooling(start + AUTH, Cause::Auth)
    );
    assert_eq!(
        tracker.state(&same_provider_other_key, start),
        State::Available
    );
    assert_eq!(tracker.state(&other_provider, start), State::Available);
    // The success of another target did not clear the count of this one.
    fail(&tracker, &same_provider_other_key, 1, start);
    assert_eq!(
        tracker.state(&same_provider_other_key, start),
        cooling(start + FIRST, Cause::Failures)
    );
}

#[test]
fn a_disabled_tracker_keeps_nothing_and_always_answers_available() {
    let start = Instant::now();
    let tracker = HealthTracker::new(&HealthConfig {
        enabled: false,
        ..config()
    });

    for (failure, _) in failures() {
        for _ in 0..5 {
            tracker.record_failure(&one(), &failure, start, start);
        }
        assert_eq!(tracker.state(&one(), start), State::Available);
    }
    tracker.record_success(&one(), start, start);
    tracker.record_cut(&one(), FIRST, FIRST, start, start);

    assert_eq!(tracker.state(&one(), start), State::Available);
    assert_eq!(tracker.tracked(), 0);
}

/// The tracker holds a record for a key that had a quota or auth error and
/// one for a target that had a counted failure, until a success clears it.
#[test]
fn the_tracker_grows_by_keys_and_targets_and_not_by_calls() {
    let start = Instant::now();
    let tracker = tracker();
    let other = target("second", 0, "model-a");
    let other_model = target("second", 0, "model-b");

    tracker.record_success(&one(), start, start);
    assert_eq!(tracker.state(&one(), start), State::Available);
    assert_eq!(tracker.tracked(), 0);

    for round in 0..100 {
        let now = start + Duration::from_secs(round);
        fail(&tracker, &one(), 1, now);
        // Two models of one key: one record, for the key.
        tracker.record_failure(&other, &error(ErrorKind::Quota), now, now);
        tracker.record_failure(&other_model, &error(ErrorKind::Auth), now, now);
        assert_eq!(tracker.tracked(), 2, "one target and one key");
        tracker.record_success(&one(), now, now);
        assert_eq!(tracker.tracked(), 1, "the success cleared its target");
    }

    // A counted failure is kept for the target: two models, two records.
    let end = start + Duration::from_secs(100);
    fail(&tracker, &one(), 1, end);
    fail(&tracker, &target("first", 0, "model-b"), 1, end);
    assert_eq!(tracker.tracked(), 3);
}

#[test]
fn a_tracker_is_shared_between_threads() {
    fn shared<T: Send + Sync>(_: &T) {}
    let start = Instant::now();
    let tracker = tracker();
    shared(&tracker);
    let targets = [one(), target("second", 0, "model-a")];

    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for target in &targets {
                    fail(&tracker, target, 25, start);
                    let _ = tracker.state(target, start);
                }
            });
        }
    });

    for target in &targets {
        assert_eq!(
            tracker.state(target, start),
            cooling(start + FIRST, Cause::Failures)
        );
    }
    assert_eq!(tracker.tracked(), 2);
}

#[tokio::test(start_paused = true)]
async fn under_paused_time_a_cooldown_ends_when_the_clock_reaches_it() {
    let tracker = tracker();
    let start = Instant::now();
    tracker.record_failure(&one(), &error(ErrorKind::Quota), start, start);

    tokio::time::advance(QUOTA - TICK).await;
    assert_eq!(
        tracker.state(&one(), Instant::now()),
        cooling(start + QUOTA, Cause::Quota)
    );

    tokio::time::advance(TICK).await;
    assert_eq!(Instant::now(), start + QUOTA);
    assert_eq!(tracker.state(&one(), Instant::now()), State::Available);
}
