//! The health tracker: what belongs to a key and what to a target, a
//! success of a call that began before a cooldown, a call that its caller
//! cut, and which target is worth a try when all are cooling down.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_health_common;
mod routing_kinds;

use std::time::Duration;

use routing_health_common::{
    AUTH, FIRST, QUOTA, TICK, config, cooling, error, fail, one, target, timeout, tracker,
};
use speakmux_core::config::HealthConfig;
use speakmux_core::routing::health::{Cause, HealthTracker, State};
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

const STEP: Duration = Duration::from_millis(800);

#[test]
fn a_quota_or_auth_error_sets_the_key_aside_for_every_model() {
    let start = Instant::now();
    let cases = [
        (ErrorKind::Quota, QUOTA, Cause::Quota),
        (ErrorKind::Auth, AUTH, Cause::Auth),
    ];
    for (kind, length, cause) in cases {
        let tracker = tracker();

        tracker.record_failure(&one(), &error(kind), start, start);

        let set_aside = cooling(start + length, cause);
        for model in ["model-a", "model-b", "a-model-never-called"] {
            assert_eq!(tracker.state(&target("first", 0, model), start), set_aside);
        }
        // Another key of the entry, and the same place in another entry.
        for other in [
            target("first", 1, "model-a"),
            target("second", 0, "model-a"),
        ] {
            assert_eq!(tracker.state(&other, start), State::Available);
        }
        assert_eq!(tracker.tracked(), 1, "one record for the key");
    }
}

#[test]
fn failures_in_a_row_are_counted_for_each_model_of_a_key() {
    let start = Instant::now();
    let tracker = tracker();
    let other_model = target("first", 0, "model-b");

    fail(&tracker, &one(), 2, start);
    fail(&tracker, &other_model, 2, start);
    assert_eq!(tracker.state(&one(), start), State::Available);
    assert_eq!(tracker.state(&other_model, start), State::Available);

    fail(&tracker, &one(), 1, start);

    assert_eq!(
        tracker.state(&one(), start),
        cooling(start + FIRST, Cause::Failures)
    );
    assert_eq!(tracker.state(&other_model, start), State::Available);
}

/// The state of a target is the more restrictive of what is known of its
/// key and of the target itself.
#[test]
fn the_state_of_a_target_joins_the_cooldown_of_its_key_and_its_own() {
    let start = Instant::now();
    let short = error(ErrorKind::Quota).with_retry_after(Duration::from_secs(5));
    let other_model = target("first", 0, "model-b");

    // Failures of `model-a` for 10 s, then a quota wait of 5 s for the key.
    let tracker = tracker();
    fail(&tracker, &one(), 3, start);
    tracker.record_failure(&other_model, &short, start, start + TICK);
    assert_eq!(
        tracker.state(&one(), start + TICK),
        cooling(start + FIRST, Cause::Failures)
    );
    assert_eq!(
        tracker.state(&other_model, start + TICK),
        cooling(start + TICK + Duration::from_secs(5), Cause::Quota)
    );

    // A rejected key is the cause wherever it meets a cooldown, even when
    // its own time would end first.
    let tracker = HealthTracker::new(&HealthConfig {
        auth_cooldown_ms: 5_000,
        ..config()
    });
    fail(&tracker, &one(), 3, start);
    tracker.record_failure(&other_model, &error(ErrorKind::Auth), start, start + TICK);
    assert_eq!(
        tracker.state(&one(), start + TICK),
        cooling(start + FIRST, Cause::Auth)
    );
    assert_eq!(
        tracker.state(&other_model, start + TICK),
        cooling(start + TICK + Duration::from_secs(5), Cause::Auth)
    );
}

/// A cooldown of the key that starts at the moment the target's own ends is
/// a new one, not part of the first: a call that began before it did is
/// left out when it fails after it.
#[test]
fn a_cooldown_that_starts_when_another_ends_is_a_new_one() {
    let start = Instant::now();
    let tracker = tracker();
    fail(&tracker, &one(), 3, start);
    let ended = start + FIRST;
    tracker.record_failure(&one(), &error(ErrorKind::Quota), ended, ended);
    assert_eq!(
        tracker.state(&one(), ended),
        cooling(ended + QUOTA, Cause::Quota)
    );

    // Began during the first cooldown and before the second.
    let began = start + Duration::from_secs(5);
    tracker.record_failure(&one(), &timeout(), began, ended + QUOTA);

    assert_eq!(tracker.state(&one(), ended + QUOTA), State::Available);
}

/// A failure of one model is not counted while the key is set aside because
/// of another model.
#[test]
fn a_failure_is_not_counted_while_the_key_is_set_aside() {
    let start = Instant::now();
    let tracker = tracker();
    let other_model = target("first", 0, "model-b");
    tracker.record_failure(&one(), &error(ErrorKind::Quota), start, start);

    fail(&tracker, &other_model, 5, start + TICK);

    let ended = start + QUOTA;
    assert_eq!(tracker.state(&other_model, ended), State::Available);
    fail(&tracker, &other_model, 2, ended);
    assert_eq!(tracker.state(&other_model, ended), State::Available);
}

/// The reviewer's case: a call that began before the target was set aside
/// answers while the cooldown runs. The cooldown goes on.
#[test]
fn a_success_of_a_call_that_began_before_the_cooldown_changes_nothing() {
    let start = Instant::now();
    let limited = start + Duration::from_millis(100);
    let answered = start + Duration::from_millis(500);
    let cases = [
        (ErrorKind::Quota, QUOTA, Cause::Quota),
        (ErrorKind::Auth, AUTH, Cause::Auth),
    ];
    for (kind, length, cause) in cases {
        let tracker = tracker();
        tracker.record_failure(&one(), &error(kind), limited, limited);

        // Began before the cooldown, and at the very moment it began.
        tracker.record_success(&one(), start, answered);
        tracker.record_success(&one(), limited, answered);

        assert_eq!(
            tracker.state(&one(), answered),
            cooling(limited + length, cause)
        );

        // Began one tick into the cooldown: it ends.
        tracker.record_success(&one(), limited + TICK, answered);
        assert_eq!(tracker.state(&one(), answered), State::Available);
        assert_eq!(tracker.tracked(), 0);
    }
}

#[test]
fn a_success_of_an_older_call_keeps_a_failure_cooldown_and_its_doubling() {
    let start = Instant::now();
    let tracker = tracker();
    fail(&tracker, &one(), 3, start);

    tracker.record_success(&one(), start - TICK, start + TICK);

    let until = start + FIRST;
    assert_eq!(
        tracker.state(&one(), start + TICK),
        cooling(until, Cause::Failures)
    );
    // The doubling was kept too: the next cooldown is twice the first.
    fail(&tracker, &one(), 1, until);
    assert_eq!(
        tracker.state(&one(), until),
        cooling(until + FIRST * 2, Cause::Failures)
    );
}

/// With no cooldown running a success clears the count, whenever its call
/// began.
#[test]
fn a_success_of_an_older_call_clears_the_count_when_no_cooldown_runs() {
    let start = Instant::now();
    let tracker = tracker();
    fail(&tracker, &one(), 2, start);

    tracker.record_success(&one(), start - FIRST, start + TICK);

    fail(&tracker, &one(), 2, start + TICK);
    assert_eq!(tracker.state(&one(), start + TICK), State::Available);

    // After a cooldown has ended, too.
    fail(&tracker, &one(), 1, start + TICK);
    let ended = start + TICK + FIRST;
    tracker.record_success(&one(), start, ended);
    fail(&tracker, &one(), 2, ended);
    assert_eq!(tracker.state(&one(), ended), State::Available);
}

/// A success with one model shows the key to work: it ends the cooldown of
/// the key for every model. The failures of another model stay counted.
#[test]
fn a_success_ends_the_cooldown_of_the_key_and_leaves_another_models_count() {
    let start = Instant::now();
    let tracker = tracker();
    let other_model = target("first", 0, "model-b");
    fail(&tracker, &other_model, 2, start);
    tracker.record_failure(&one(), &error(ErrorKind::Quota), start, start);

    tracker.record_success(&one(), start + TICK, start + TICK);

    assert_eq!(tracker.state(&one(), start + TICK), State::Available);
    assert_eq!(tracker.state(&other_model, start + TICK), State::Available);
    fail(&tracker, &other_model, 1, start + TICK);
    assert_eq!(
        tracker.state(&other_model, start + TICK),
        cooling(start + TICK + FIRST, Cause::Failures)
    );
}

#[test]
fn a_cut_call_counts_only_when_it_had_the_whole_time_of_its_step() {
    let start = Instant::now();
    let tracker = tracker();
    let sliver = Duration::from_millis(10);

    // What an earlier call left over, however often: nothing is kept.
    for had in [Duration::ZERO, sliver, STEP - Duration::from_nanos(1)] {
        for _ in 0..10 {
            tracker.record_cut(&one(), had, STEP, start, start + had);
        }
    }
    assert_eq!(tracker.state(&one(), start + STEP), State::Available);
    assert_eq!(tracker.tracked(), 0);

    // The whole time of the step, or more: counted like a timeout.
    tracker.record_cut(&one(), STEP, STEP, start, start + STEP);
    tracker.record_cut(&one(), STEP * 2, STEP, start, start + STEP);
    assert_eq!(tracker.state(&one(), start + STEP), State::Available);
    tracker.record_cut(&one(), STEP, STEP, start, start + STEP);
    assert_eq!(
        tracker.state(&one(), start + STEP),
        cooling(start + STEP + FIRST, Cause::Failures)
    );
}

/// A cut that counts is counted with the failures the provider reported,
/// and is left out like them when its call began before a cooldown.
#[test]
fn a_cut_call_is_counted_with_the_failures_and_by_their_rules() {
    let start = Instant::now();
    let tracker = tracker();
    fail(&tracker, &one(), 2, start);
    tracker.record_cut(&one(), STEP, STEP, start, start + STEP);
    let until = start + STEP + FIRST;
    assert_eq!(
        tracker.state(&one(), start + STEP),
        cooling(until, Cause::Failures)
    );

    // Began before the cooldown: not counted after its end.
    tracker.record_cut(&one(), STEP, STEP, start, until);
    assert_eq!(tracker.state(&one(), until), State::Available);
    // Began after it: the second cooldown, twice the first.
    tracker.record_cut(&one(), STEP, STEP, until, until + STEP);
    assert_eq!(
        tracker.state(&one(), until + STEP),
        cooling(until + STEP + FIRST * 2, Cause::Failures)
    );
}

/// Review focus 4, as the tracker states it: any target is worth a try when
/// all are cooling down, except one whose key was rejected.
#[test]
fn a_target_is_worth_a_try_unless_its_key_was_rejected() {
    let until = Instant::now() + FIRST;

    assert!(State::Available.worth_a_try());
    assert!(cooling(until, Cause::Quota).worth_a_try());
    assert!(cooling(until, Cause::Failures).worth_a_try());
    assert!(!cooling(until, Cause::Auth).worth_a_try());
}
