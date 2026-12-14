//! The selector: what the `latency` strategy learns from a call that
//! failed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_select_common;

use std::time::Duration;

use routing_select_common::{STAY, millis, selector, targets};
use speakmux_core::config::{LatencyConfig, Strategy};
use speakmux_core::routing::select::Selector;

fn weighted(weight: f64) -> Selector {
    Selector::new(
        Strategy::Latency,
        &LatencyConfig {
            weight,
            explore_one_in: 10,
        },
    )
}

#[test]
fn a_target_that_failed_before_it_ever_answered_is_tried_last() {
    for providers_fault in [true, false] {
        let selector = selector(Strategy::Latency);
        let targets = targets(4);
        assert_eq!(selector.order(&targets, &STAY), [0, 1, 2, 3]);

        // The first target is called and fails. The others were never
        // called and stay ahead, in written order.
        selector.record_failure(&targets[0], millis(8_000), providers_fault);
        assert_eq!(selector.order(&targets, &STAY), [1, 2, 3, 0]);

        // A measured target, however slow, comes before it too.
        selector.record(&targets[2], millis(900));
        assert_eq!(selector.order(&targets, &STAY), [1, 3, 2, 0]);
        selector.record(&targets[1], millis(7_000));
        selector.record(&targets[3], millis(50));
        assert_eq!(selector.order(&targets, &STAY), [3, 2, 1, 0]);
        assert_eq!(selector.measured(), 3);
        assert_eq!(selector.tracked(), 4);
    }
}

#[test]
fn targets_that_failed_and_never_answered_keep_their_written_order() {
    let selector = selector(Strategy::Latency);
    let targets = targets(4);
    selector.record(&targets[1], millis(300));

    // Failed in another order than the written one, any number of times,
    // and with any time allowed.
    selector.record_failure(&targets[3], millis(10), true);
    selector.record_failure(&targets[0], millis(9_000), true);
    selector.record_failure(&targets[3], millis(10), false);
    selector.record_failure(&targets[2], millis(500), false);
    selector.record_failure(&targets[0], millis(1), true);

    assert_eq!(selector.order(&targets, &STAY), [1, 0, 2, 3]);
    assert_eq!(selector.measured(), 1);
}

#[test]
fn a_target_that_failed_is_first_again_only_after_a_success_makes_it_the_fastest() {
    let selector = selector(Strategy::Latency);
    let targets = targets(2);
    selector.record(&targets[1], millis(300));
    selector.record_failure(&targets[0], millis(8_000), true);
    assert_eq!(selector.order(&targets, &STAY), [1, 0]);

    // Its first answer is its first measurement, taken as it is: the time
    // it was allowed when it failed is not part of it. Slower than the
    // other, it stays behind.
    selector.record(&targets[0], millis(400));
    assert_eq!(selector.order(&targets, &STAY), [1, 0]);
    assert_eq!(selector.measured(), 2);

    // 0.2 x 10 + 0.8 x 400 = 322, still behind 300; then 259.6.
    selector.record(&targets[0], millis(10));
    assert_eq!(selector.order(&targets, &STAY), [1, 0]);
    selector.record(&targets[0], millis(10));
    assert_eq!(selector.order(&targets, &STAY), [0, 1]);
}

#[test]
fn a_failure_that_is_the_providers_fault_counts_as_a_call_of_the_time_allowed() {
    let micros = Duration::from_micros;
    let selector = weighted(0.2);
    let targets = targets(2);
    selector.record(&targets[0], millis(100));

    // 0.2 x 5000 + 0.8 x 100 = 1080.
    selector.record_failure(&targets[0], millis(5_000), true);

    selector.record(&targets[1], micros(1_079_999));
    assert_eq!(selector.order(&targets, &STAY), [1, 0]);
    let selector = weighted(0.2);
    selector.record(&targets[0], millis(100));
    selector.record_failure(&targets[0], millis(5_000), true);
    selector.record(&targets[1], micros(1_080_001));
    assert_eq!(selector.order(&targets, &STAY), [0, 1]);
}

/// A failure late in a step comes with little time: mixed in as it is, it
/// would make the target that just failed look faster.
#[test]
fn a_failure_never_lowers_an_average() {
    let micros = Duration::from_micros;
    let selector = selector(Strategy::Latency);
    let targets = targets(3);
    selector.record(&targets[0], millis(2_000));
    selector.record(&targets[1], millis(1_800));
    assert_eq!(selector.order(&targets[..2], &STAY), [1, 0]);

    // 0.2 x 100 + 0.8 x 2000 would be 1620, ahead of 1800.
    selector.record_failure(&targets[0], millis(100), true);

    assert_eq!(selector.order(&targets[..2], &STAY), [1, 0]);
    // The average did not drop at all: a target just under 2000 ms is
    // still ahead of it.
    selector.record(&targets[2], micros(1_999_999));
    assert_eq!(selector.order(&targets, &STAY), [1, 2, 0]);

    // The same for a call that was cut after the whole of a short step.
    selector.record_cut(&targets[0], millis(100), millis(100));
    assert_eq!(selector.order(&targets, &STAY), [1, 2, 0]);
}

#[test]
fn a_target_that_is_fast_and_then_times_out_falls_behind_a_steady_one() {
    let selector = selector(Strategy::Latency);
    let targets = targets(2);
    selector.record(&targets[0], millis(50));
    selector.record(&targets[1], millis(400));
    assert_eq!(selector.order(&targets, &STAY), [0, 1]);

    // Fast when it answers, but it times out every other call, each time
    // after the 8 s it was allowed. Its average rises with each timeout
    // and it does not stay first.
    selector.record_failure(&targets[0], millis(8_000), true);
    assert_eq!(selector.order(&targets, &STAY), [1, 0]);
    for _ in 0..5 {
        selector.record(&targets[0], millis(50));
        selector.record_failure(&targets[0], millis(8_000), true);
        assert_eq!(selector.order(&targets, &STAY), [1, 0]);
    }
}

#[test]
fn a_failure_that_is_not_the_providers_fault_leaves_the_average_alone() {
    let selector = selector(Strategy::Latency);
    let targets = targets(2);
    selector.record(&targets[0], millis(100));
    selector.record(&targets[1], millis(101));

    for _ in 0..20 {
        selector.record_failure(&targets[0], millis(8_000), false);
    }

    assert_eq!(selector.order(&targets, &STAY), [0, 1]);
    assert_eq!(selector.measured(), 2);
    assert_eq!(selector.tracked(), 2);
}

#[test]
fn a_time_allowed_that_makes_no_sense_counts_as_the_longest_deadline() {
    let selector = weighted(0.5);
    let targets = targets(2);
    let day = Duration::from_millis(speakmux_core::config::MAX_MILLIS);
    selector.record(&targets[0], day);
    selector.record(&targets[1], day + Duration::from_secs(1));

    // Held to a day, the average of the first target stays a day.
    selector.record_failure(&targets[0], Duration::MAX, true);

    assert_eq!(selector.order(&targets, &STAY), [0, 1]);
}

#[test]
fn failures_do_not_grow_what_the_selector_keeps() {
    let selector = selector(Strategy::Latency);
    let targets = targets(3);

    for round in 0..100_u64 {
        selector.record_failure(&targets[0], millis(round), true);
        selector.record_failure(&targets[1], millis(round), false);
        selector.record(&targets[1], millis(round));
    }

    assert_eq!(selector.tracked(), 2);
    assert_eq!(selector.measured(), 1);
}

#[test]
fn ordered_and_round_robin_ignore_failures_and_keep_nothing() {
    let targets = targets(3);
    let ordered = selector(Strategy::Ordered);
    let round_robin = selector(Strategy::RoundRobin);

    for selector in [&ordered, &round_robin] {
        for target in &targets {
            selector.record_failure(target, millis(8_000), true);
            selector.record_failure(target, millis(8_000), false);
        }
        assert_eq!(selector.tracked(), 0);
        assert_eq!(selector.measured(), 0);
    }

    assert_eq!(ordered.order(&targets, &STAY), [0, 1, 2]);
    assert_eq!(ordered.order(&targets, &STAY), [0, 1, 2]);
    assert_eq!(round_robin.order(&targets, &STAY), [0, 1, 2]);
    assert_eq!(round_robin.order(&targets, &STAY), [1, 2, 0]);
}

/// A call cut after the whole time of its step is recorded like a failure
/// of the provider that was allowed that time.
#[test]
fn a_call_cut_after_the_whole_time_of_its_step_makes_its_target_slow() {
    let step = millis(800);
    for had in [step, step * 2] {
        let selector = weighted(1.0);
        let targets = targets(3);
        selector.record(&targets[0], millis(100));
        selector.record(&targets[1], millis(300));
        assert_eq!(selector.order(&targets, &STAY), [2, 0, 1]);

        selector.record_cut(&targets[0], had, step);
        // A target that was never called and is cut is called from then on.
        selector.record_cut(&targets[2], had, step);

        assert_eq!(selector.order(&targets, &STAY), [1, 0, 2]);
        assert_eq!(selector.tracked(), 3);
    }
}

/// A call cut after what an earlier call left of the step teaches nothing:
/// the average stays, and a target that was never called is still one.
#[test]
fn a_call_cut_after_part_of_the_time_of_its_step_changes_nothing() {
    let step = millis(800);
    for had in [Duration::ZERO, millis(10), step - Duration::from_nanos(1)] {
        let selector = weighted(1.0);
        let targets = targets(3);
        selector.record(&targets[0], millis(300));
        selector.record(&targets[1], millis(200));

        for _ in 0..5 {
            // Mixed in as a time, 10 ms would put the first target ahead.
            selector.record_cut(&targets[0], had, step);
            selector.record_cut(&targets[2], had, step);
        }

        assert_eq!(selector.order(&targets, &STAY), [2, 1, 0]);
        assert_eq!(selector.measured(), 2);
        assert_eq!(selector.tracked(), 2);
    }
}

#[test]
fn a_cut_call_is_not_kept_by_ordered_and_round_robin() {
    for strategy in [Strategy::Ordered, Strategy::RoundRobin] {
        let selector = selector(strategy);
        let targets = targets(2);

        selector.record_cut(&targets[0], millis(800), millis(800));

        assert_eq!(selector.tracked(), 0);
    }
}
