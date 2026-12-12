//! The health tracker: cooldowns that overlap, a rejected key that stays
//! marked as rejected, and failures of calls that began before a cooldown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_health_common;
mod routing_kinds;

use std::time::Duration;

use routing_health_common::{
    AUTH, FIRST, QUOTA, TICK, config, cooling, error, fail, failures, one, target, timeout, tracker,
};
use speakmux_core::config::HealthConfig;
use speakmux_core::routing::health::{Cause, HealthTracker, State};
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

/// A tracker whose quota cooldown (40 s) is longer than the one of a
/// rejected key (5 s).
fn short_auth() -> HealthTracker {
    HealthTracker::new(&HealthConfig {
        auth_cooldown_ms: 5_000,
        ..config()
    })
}

const SHORT_AUTH: Duration = Duration::from_secs(5);

#[test]
fn a_failure_during_a_cooldown_neither_lengthens_nor_doubles_it() {
    let start = Instant::now();
    let tracker = tracker();
    fail(&tracker, &one(), 3, start);
    let until = start + FIRST;

    fail(&tracker, &one(), 5, start + Duration::from_secs(1));
    fail(&tracker, &one(), 5, until - TICK);

    assert_eq!(
        tracker.state(&one(), until - TICK),
        cooling(until, Cause::Failures)
    );
    fail(&tracker, &one(), 1, until);
    assert_eq!(
        tracker.state(&one(), until),
        cooling(until + Duration::from_secs(20), Cause::Failures)
    );
}

#[test]
fn of_two_cooldowns_the_one_that_ends_later_stays() {
    let start = Instant::now();
    let tracker = tracker();
    let short = error(ErrorKind::Quota).with_retry_after(Duration::from_secs(5));

    // A short quota wait, then the configured one: the longer one takes over.
    tracker.record_failure(&one(), &short, start, start);
    tracker.record_failure(&one(), &error(ErrorKind::Quota), start, start + TICK);
    assert_eq!(
        tracker.state(&one(), start + TICK),
        cooling(start + TICK + QUOTA, Cause::Quota)
    );
    // And a short one after it changes nothing.
    tracker.record_failure(&one(), &short, start, start + TICK);
    assert_eq!(
        tracker.state(&one(), start + TICK),
        cooling(start + TICK + QUOTA, Cause::Quota)
    );

    // A failure cooldown, then a quota wait that ends later.
    let other = target("second", 0, "model-a");
    fail(&tracker, &other, 3, start);
    tracker.record_failure(&other, &error(ErrorKind::Quota), start, start);
    assert_eq!(
        tracker.state(&other, start),
        cooling(start + QUOTA, Cause::Quota)
    );

    // Two that end at the same time: the first stays.
    let third = target("third", 0, "model-a");
    fail(&tracker, &third, 3, start);
    let same_end = error(ErrorKind::Quota).with_retry_after(FIRST);
    tracker.record_failure(&third, &same_end, start, start);
    assert_eq!(
        tracker.state(&third, start),
        cooling(start + FIRST, Cause::Failures)
    );
}

#[test]
fn a_cooldown_that_ended_is_replaced_by_a_shorter_new_one() {
    let start = Instant::now();
    let tracker = tracker();
    tracker.record_failure(&one(), &error(ErrorKind::Quota), start, start);
    let after = start + QUOTA;
    let short = error(ErrorKind::Quota).with_retry_after(Duration::from_secs(5));

    tracker.record_failure(&one(), &short, after, after);

    assert_eq!(
        tracker.state(&one(), after),
        cooling(after + Duration::from_secs(5), Cause::Quota)
    );
}

#[test]
fn a_rejected_key_during_a_longer_quota_wait_is_marked_rejected_until_the_later_end() {
    let start = Instant::now();
    let tracker = short_auth();
    tracker.record_failure(&one(), &error(ErrorKind::Quota), start, start);
    assert_eq!(
        tracker.state(&one(), start),
        cooling(start + QUOTA, Cause::Quota)
    );

    // The key's own cooldown would end first. The cause still becomes the
    // rejected key, and the end stays the later one.
    let rejected = start + TICK;
    assert!(rejected + SHORT_AUTH < start + QUOTA);
    tracker.record_failure(&one(), &error(ErrorKind::Auth), rejected, rejected);

    let until = start + QUOTA;
    assert_eq!(tracker.state(&one(), rejected), cooling(until, Cause::Auth));
    assert_eq!(
        tracker.state(&one(), until - TICK),
        cooling(until, Cause::Auth)
    );
    assert_eq!(tracker.state(&one(), until), State::Available);
}

#[test]
fn a_rejected_key_takes_over_a_cooldown_that_ends_sooner() {
    let start = Instant::now();
    let tracker = tracker();
    let short = error(ErrorKind::Quota).with_retry_after(Duration::from_secs(5));
    tracker.record_failure(&one(), &short, start, start);
    let other = target("second", 0, "model-a");
    fail(&tracker, &other, 3, start);

    let rejected = start + TICK;
    for target in [&one(), &other] {
        tracker.record_failure(target, &error(ErrorKind::Auth), rejected, rejected);
        assert_eq!(
            tracker.state(target, rejected),
            cooling(rejected + AUTH, Cause::Auth)
        );
    }
}

#[test]
fn a_quota_error_at_any_time_leaves_a_rejected_key_marked_rejected() {
    let start = Instant::now();
    let short = error(ErrorKind::Quota).with_retry_after(Duration::from_secs(1));

    // A quota wait that ends no later than the key's cooldown, whenever it
    // comes: nothing changes.
    for at in [start, start + TICK, start + AUTH - Duration::from_secs(1)] {
        let tracker = tracker();
        tracker.record_failure(&one(), &error(ErrorKind::Auth), start, start);
        tracker.record_failure(&one(), &short, at, at);
        assert_eq!(
            tracker.state(&one(), at),
            cooling(start + AUTH, Cause::Auth)
        );
    }

    // One that ends later does not shorten the cooldown and does not turn
    // the key into one that is only out of quota: the later end, still as a
    // rejected key.
    let tracker = short_auth();
    tracker.record_failure(&one(), &error(ErrorKind::Auth), start, start);
    for at in [start, start + TICK, start + SHORT_AUTH - TICK] {
        tracker.record_failure(&one(), &error(ErrorKind::Quota), at, at);
        assert_eq!(tracker.state(&one(), at), cooling(at + QUOTA, Cause::Auth));
    }

    // Once the cooldown has ended, a quota error is a quota cooldown again.
    let after = start + SHORT_AUTH - TICK + QUOTA;
    tracker.record_failure(&one(), &short, after, after);
    assert_eq!(
        tracker.state(&one(), after),
        cooling(after + Duration::from_secs(1), Cause::Quota)
    );
}

/// Failures of calls that began after the key was rejected are counted and
/// start the target's own cooldown, once. Where it overlaps the key's the
/// target stays marked as one with a rejected key.
#[test]
fn failures_in_a_row_leave_a_rejected_key_marked_rejected() {
    let start = Instant::now();
    let tracker = short_auth();
    tracker.record_failure(&one(), &error(ErrorKind::Auth), start, start);

    fail(&tracker, &one(), 2, start + TICK);
    assert_eq!(
        tracker.state(&one(), start + TICK),
        cooling(start + SHORT_AUTH, Cause::Auth)
    );
    // The threshold, and more: one failure cooldown, not lengthened.
    fail(&tracker, &one(), 10, start + TICK);

    let until = start + TICK + FIRST;
    assert_eq!(
        tracker.state(&one(), start + TICK),
        cooling(until, Cause::Auth)
    );
    assert_eq!(tracker.state(&one(), until), State::Available);
    // Another model of the key has only the key's cooldown.
    let other_model = target("first", 0, "model-b");
    assert_eq!(
        tracker.state(&other_model, start + SHORT_AUTH),
        State::Available
    );
}

/// A target hangs for 8 s on every call, and in the middle of each call its
/// key gets a quota error that asks for a wait of 1 s. The wait is over
/// when the call fails and says nothing of the target: every failure is
/// counted, and the target is set aside at the threshold.
#[test]
fn a_short_quota_wait_of_the_key_during_a_call_leaves_its_failure_counted() {
    let start = Instant::now();
    let tracker = tracker();
    let other_model = target("first", 0, "model-b");
    let short = error(ErrorKind::Quota).with_retry_after(Duration::from_secs(1));
    let hangs = Duration::from_secs(8);

    let mut began = start;
    for _ in 0..3 {
        assert_eq!(tracker.state(&one(), began), State::Available);
        let limited = began + hangs / 2;
        tracker.record_failure(&other_model, &short, limited, limited);
        tracker.record_failure(&one(), &timeout(), began, began + hangs);
        began += hangs;
    }

    assert_eq!(
        tracker.state(&one(), began),
        cooling(began + FIRST, Cause::Failures)
    );
    // The same for a call that its caller cut after the whole time of its
    // step.
    let cut = target("first", 0, "model-c");
    for call in 0..3 {
        let began = start + hangs * call;
        let limited = began + hangs / 2;
        tracker.record_failure(&other_model, &short, limited, limited);
        tracker.record_cut(&cut, hangs, hangs, began, began + hangs);
    }
    assert_eq!(
        tracker.state(&cut, start + hangs * 3),
        cooling(start + hangs * 3 + FIRST, Cause::Failures)
    );
}

#[test]
fn a_failure_of_a_call_that_began_before_the_cooldown_is_not_counted() {
    let start = Instant::now();
    let tracker = tracker();
    fail(&tracker, &one(), 3, start);
    let ended = start + FIRST + Duration::from_secs(1);

    // Calls that were under way when the cooldown started and failed after
    // it had ended: it has already answered for that time.
    for began in [start - Duration::from_secs(2), start] {
        for _ in 0..5 {
            tracker.record_failure(&one(), &timeout(), began, ended);
        }
        assert_eq!(tracker.state(&one(), ended), State::Available);
    }

    // A call that began after the cooldown had ended starts the next one,
    // which is the second and so twice the first: the late failures did not
    // double anything.
    tracker.record_failure(&one(), &timeout(), ended, ended + TICK);
    assert_eq!(
        tracker.state(&one(), ended + TICK),
        cooling(ended + TICK + FIRST * 2, Cause::Failures)
    );
}

#[test]
fn a_call_that_began_while_the_cooldown_ran_counts_when_it_fails_after_it() {
    let start = Instant::now();
    let tracker = tracker();
    fail(&tracker, &one(), 3, start);
    let ended = start + FIRST;

    // The one call a chain makes to a target that is cooling down, because
    // no other target is left.
    tracker.record_failure(&one(), &timeout(), start + TICK, ended);

    assert_eq!(
        tracker.state(&one(), ended),
        cooling(ended + FIRST * 2, Cause::Failures)
    );
}

/// Only the target's own cooldown leaves a failure out. A call that began
/// before a quota or auth cooldown of the key and fails after it is the
/// third failure in a row.
#[test]
fn a_late_failure_counts_after_a_quota_or_auth_cooldown() {
    let start = Instant::now();
    for (kind, length) in [(ErrorKind::Quota, QUOTA), (ErrorKind::Auth, AUTH)] {
        let tracker = tracker();
        fail(&tracker, &one(), 2, start);
        tracker.record_failure(&one(), &error(kind), start, start + TICK);
        let ended = start + TICK + length;

        tracker.record_failure(&one(), &timeout(), start, ended);

        assert_eq!(
            tracker.state(&one(), ended),
            cooling(ended + FIRST, Cause::Failures)
        );
    }
}

#[test]
fn a_quota_or_auth_error_of_a_call_that_began_before_the_cooldown_still_applies() {
    let start = Instant::now();
    let began = start - Duration::from_secs(2);
    let cases = [
        (ErrorKind::Quota, QUOTA, Cause::Quota),
        (ErrorKind::Auth, AUTH, Cause::Auth),
    ];
    for (kind, length, cause) in cases {
        let tracker = tracker();
        fail(&tracker, &one(), 3, start);
        let ended = start + FIRST;

        // It says something about the key, whenever the call began.
        tracker.record_failure(&one(), &error(kind), began, ended);

        assert_eq!(tracker.state(&one(), ended), cooling(ended + length, cause));
    }
}

#[test]
fn every_kind_of_failure_of_a_late_call_has_its_effect_or_none() {
    let start = Instant::now();
    for (failure, _) in failures() {
        let tracker = tracker();
        fail(&tracker, &one(), 3, start);
        let ended = start + FIRST;

        tracker.record_failure(&one(), &failure, start, ended);

        // Never a failure cooldown: only a quota or auth error does anything.
        match tracker.state(&one(), ended) {
            State::Available => assert!(
                !matches!(failure.kind(), ErrorKind::Quota | ErrorKind::Auth),
                "{failure:?}"
            ),
            State::CoolingDown { cause, .. } => {
                assert_ne!(cause, Cause::Failures, "{failure:?}");
            }
        }
    }
}

#[test]
fn cooldowns_that_were_joined_began_when_the_first_of_them_did() {
    let start = Instant::now();
    let tracker = tracker();
    fail(&tracker, &one(), 3, start);
    // A quota error two seconds on lengthens the cooldown that is running.
    let joined = start + Duration::from_secs(2);
    tracker.record_failure(&one(), &error(ErrorKind::Quota), joined, joined);
    let ended = joined + QUOTA;
    assert_eq!(tracker.state(&one(), joined), cooling(ended, Cause::Quota));

    // A call that began between the two, after the cooldown had started:
    // its failure after the end counts, and starts the second failure
    // cooldown.
    let between = start + Duration::from_secs(1);
    tracker.record_failure(&one(), &timeout(), between, ended);

    assert_eq!(
        tracker.state(&one(), ended),
        cooling(ended + FIRST * 2, Cause::Failures)
    );
}
