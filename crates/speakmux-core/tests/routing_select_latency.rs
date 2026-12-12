//! The selector: the `latency` strategy, its moving average and the calls
//! that explore.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_select_common;

use std::time::Duration;

use routing_select_common::{STAY, Script, is_permutation, millis, selector, target, targets};
use speakmux_core::config::{LatencyConfig, Strategy};
use speakmux_core::routing::select::Selector;
use speakmux_core::routing::time::FixedJitter;

#[test]
fn latency_tries_unmeasured_targets_first_in_written_order() {
    let selector = selector(Strategy::Latency);
    let targets = targets(4);

    assert_eq!(selector.order(&targets, &STAY), [0, 1, 2, 3]);

    selector.record(&targets[0], millis(10));
    assert_eq!(selector.order(&targets, &STAY), [1, 2, 3, 0]);

    selector.record(&targets[2], millis(5));
    assert_eq!(selector.order(&targets, &STAY), [1, 3, 2, 0]);
}

#[test]
fn latency_tries_measured_targets_fastest_first_and_equal_ones_as_written() {
    let selector = selector(Strategy::Latency);
    let targets = targets(4);

    selector.record(&targets[0], millis(300));
    selector.record(&targets[1], millis(100));
    selector.record(&targets[2], millis(300));
    selector.record(&targets[3], millis(100));

    assert_eq!(selector.order(&targets, &STAY), [1, 3, 0, 2]);
    assert_eq!(selector.order(&targets, &STAY), [1, 3, 0, 2]);
    assert_eq!(selector.measured(), 4);
}

/// The place of `series` against a target measured once at `other`: true
/// when the target with the series is tried first.
fn series_is_faster_than(weight: f64, series: &[u64], other: Duration) -> bool {
    let selector = Selector::new(
        Strategy::Latency,
        &LatencyConfig {
            weight,
            explore_one_in: 10,
        },
    );
    let targets = targets(2);
    for value in series {
        selector.record(&targets[0], millis(*value));
    }
    selector.record(&targets[1], other);
    selector.order(&targets, &STAY) == [0, 1]
}

#[test]
fn the_average_gives_the_newest_value_its_weight() {
    let micros = Duration::from_micros;

    // The first value is taken as it is.
    assert!(series_is_faster_than(0.2, &[100], micros(100_001)));
    assert!(!series_is_faster_than(0.2, &[100], micros(99_999)));

    // 0.2 x 200 + 0.8 x 100 = 120.
    assert!(series_is_faster_than(0.2, &[100, 200], micros(120_001)));
    assert!(!series_is_faster_than(0.2, &[100, 200], micros(119_999)));

    // Then 0.2 x 20 + 0.8 x 120 = 100, and 0.2 x 1000 + 0.8 x 100 = 280.
    assert!(series_is_faster_than(0.2, &[100, 200, 20], micros(100_001)));
    assert!(!series_is_faster_than(0.2, &[100, 200, 20], micros(99_999)));
    let series = [100, 200, 20, 1000];
    assert!(series_is_faster_than(0.2, &series, micros(280_001)));
    assert!(!series_is_faster_than(0.2, &series, micros(279_999)));

    // Another weight: 0.5 x 200 + 0.5 x 100 = 150.
    assert!(series_is_faster_than(0.5, &[100, 200], micros(150_001)));
    assert!(!series_is_faster_than(0.5, &[100, 200], micros(149_999)));

    // A weight of 1 keeps only the newest value.
    assert!(series_is_faster_than(1.0, &[100, 900, 40], micros(40_001)));
    assert!(!series_is_faster_than(1.0, &[100, 900, 40], micros(39_999)));
}

#[test]
fn latency_asks_the_jitter_once_for_each_order_and_never_to_record() {
    let selector = selector(Strategy::Latency);
    let targets = targets(2);
    let jitter = Script::new(&[1.0]);

    selector.record(&targets[0], millis(10));
    assert_eq!(jitter.asked(), 0);
    for asked in 1..=3 {
        let _ = selector.order(&targets, &jitter);
        assert_eq!(jitter.asked(), asked);
    }
}

#[test]
fn latency_explores_when_the_jitter_is_below_one_in_explore_one_in() {
    let targets = targets(2);
    // One in ten: below 0.1 explores, 0.1 and above does not.
    for (fraction, explores) in [(0.0, true), (0.099, true), (0.1, false), (0.5, false)] {
        let selector = selector(Strategy::Latency);
        selector.record(&targets[0], millis(900));
        selector.record(&targets[1], millis(10));

        let order = selector.order(&targets, &FixedJitter(fraction));

        // Round-robin order starts at the first place; latency order puts
        // the fast second target first.
        let expected = if explores { [0, 1] } else { [1, 0] };
        assert_eq!(order, expected, "fraction {fraction}");
    }
}

#[test]
fn latency_with_explore_one_in_one_is_always_round_robin() {
    let selector = Selector::new(
        Strategy::Latency,
        &LatencyConfig {
            weight: 0.2,
            explore_one_in: 1,
        },
    );
    let targets = targets(3);
    selector.record(&targets[2], millis(1));
    selector.record(&targets[1], millis(50));
    selector.record(&targets[0], millis(900));

    // Even the largest value a jitter gives explores.
    for jitter in [0.0, 0.5, 0.999_999, 1.0] {
        let orders: Vec<Vec<usize>> = (0..3)
            .map(|_| selector.order(&targets, &FixedJitter(jitter)))
            .collect();
        assert_eq!(orders, [[0, 1, 2], [1, 2, 0], [2, 0, 1]]);
    }
}

#[test]
fn a_fast_target_is_first_nine_times_in_ten_and_a_slow_one_is_still_tried() {
    let selector = selector(Strategy::Latency);
    let (slow, fast) = (target("slow"), target("fast"));
    let targets = [slow.clone(), fast.clone()];
    selector.record(&slow, millis(900));
    selector.record(&fast, millis(50));
    // One value in ten is below one in ten: the fourth call of every ten
    // explores.
    let jitter = Script::new(&[0.9, 0.5, 0.3, 0.05, 0.7, 0.1, 0.99, 0.2, 0.6, 0.4]);

    let firsts: Vec<usize> = (0..20)
        .map(|_| {
            let order = selector.order(&targets, &jitter);
            assert!(is_permutation(&order, 2), "{order:?}");
            // What the engine does: the first target answers and is measured.
            let latency = if order[0] == 0 { 900 } else { 50 };
            selector.record(&targets[order[0]], millis(latency));
            order[0]
        })
        .collect();

    // The slow target is at place 0 and the fast one at place 1. The first
    // exploring call uses round-robin order from place 0, so the slow target
    // is first; the second one starts at place 1, where the fast one is.
    let mut expected = vec![1; 20];
    expected[3] = 0;
    assert_eq!(firsts, expected);
    assert_eq!(jitter.asked(), 20);
}

#[test]
fn latency_notices_a_target_that_became_faster() {
    let selector = selector(Strategy::Latency);
    let targets = targets(2);
    selector.record(&targets[0], millis(100));
    selector.record(&targets[1], millis(900));
    assert_eq!(selector.order(&targets, &STAY), [0, 1]);

    // Measured again and again at 10 ms, the second target's average falls
    // below the first one's.
    for _ in 0..20 {
        selector.record(&targets[1], millis(10));
    }

    assert_eq!(selector.order(&targets, &STAY), [1, 0]);
}

#[test]
fn the_same_target_written_twice_keeps_both_places() {
    let selector = selector(Strategy::Latency);
    let targets = [target("a"), target("b"), target("a")];
    selector.record(&targets[0], millis(100));
    selector.record(&targets[1], millis(10));

    assert_eq!(selector.order(&targets, &STAY), [1, 0, 2]);
}

#[test]
fn a_time_or_a_weight_that_makes_no_sense_does_not_break_the_order() {
    let targets = targets(3);
    for weight in [f64::NAN, f64::INFINITY, -1.0, 0.0, 7.0] {
        let selector = Selector::new(
            Strategy::Latency,
            &LatencyConfig {
                weight,
                explore_one_in: 10,
            },
        );
        for _ in 0..3 {
            selector.record(&targets[0], Duration::MAX);
            selector.record(&targets[1], Duration::ZERO);
            selector.record(&targets[2], millis(20));
        }

        // The longest time a call can be recorded with still ranks last, and
        // the order is the same on every call.
        assert_eq!(
            selector.order(&targets, &STAY),
            [1, 2, 0],
            "weight {weight}"
        );
        assert_eq!(
            selector.order(&targets, &STAY),
            [1, 2, 0],
            "weight {weight}"
        );
    }
}

#[test]
fn a_time_longer_than_any_deadline_counts_as_the_longest_one_allowed() {
    let selector = Selector::new(
        Strategy::Latency,
        &LatencyConfig {
            weight: 0.5,
            explore_one_in: 10,
        },
    );
    let targets = targets(2);
    let day = Duration::from_millis(speakmux_core::config::MAX_MILLIS);

    // If the first value were kept as it is, one more call of a day would
    // leave the average far above a day.
    selector.record(&targets[0], Duration::MAX);
    selector.record(&targets[0], day);
    selector.record(&targets[1], day + Duration::from_secs(1));

    assert_eq!(selector.order(&targets, &STAY), [0, 1]);
}

#[test]
fn a_jitter_that_is_not_a_number_does_not_explore() {
    let selector = selector(Strategy::Latency);
    let targets = targets(2);
    selector.record(&targets[0], millis(900));
    selector.record(&targets[1], millis(10));

    assert_eq!(selector.order(&targets, &FixedJitter(f64::NAN)), [1, 0]);
}
