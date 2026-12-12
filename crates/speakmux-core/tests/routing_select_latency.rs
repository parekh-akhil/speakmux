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

        // Latency order puts the fast second target first; a call that
        // explores puts the other one first.
        let expected = if explores { [0, 1] } else { [1, 0] };
        assert_eq!(order, expected, "fraction {fraction}");
    }
}

#[test]
fn with_explore_one_in_one_every_call_explores_and_the_jitter_is_not_asked() {
    let targets = targets(3);
    // Even the largest value a jitter gives explores.
    for fraction in [0.0, 0.5, 0.999_999, 1.0] {
        let selector = Selector::new(
            Strategy::Latency,
            &LatencyConfig {
                weight: 0.2,
                explore_one_in: 1,
            },
        );
        selector.record(&targets[2], millis(1));
        selector.record(&targets[1], millis(50));
        selector.record(&targets[0], millis(900));
        let jitter = Script::new(&[fraction]);

        let orders: Vec<Vec<usize>> = (0..3).map(|_| selector.order(&targets, &jitter)).collect();

        // The fastest is never first; the two others take turns, and the
        // rest follow fastest first.
        assert_eq!(orders, [[0, 2, 1], [1, 2, 0], [0, 2, 1]]);
        assert_eq!(jitter.asked(), 0);
    }
}

/// Review focus 7: one fast and one slow target. The fast one is first on
/// nine calls of ten and the slow one on the tenth, exactly.
#[test]
fn a_fast_target_is_first_nine_times_in_ten_and_the_slow_one_on_the_tenth() {
    let selector = selector(Strategy::Latency);
    let (slow, fast) = (target("slow"), target("fast"));
    let targets = [slow.clone(), fast.clone()];
    selector.record(&slow, millis(900));
    selector.record(&fast, millis(50));
    // One value in ten is below one in ten: the fourth call of every ten
    // explores.
    let jitter = Script::new(&[0.9, 0.5, 0.3, 0.05, 0.7, 0.1, 0.99, 0.2, 0.6, 0.4]);

    let firsts: Vec<usize> = (0..30)
        .map(|_| {
            let order = selector.order(&targets, &jitter);
            assert!(is_permutation(&order, 2), "{order:?}");
            // What the engine does: the first target answers and is measured.
            let latency = if order[0] == 0 { 900 } else { 50 };
            selector.record(&targets[order[0]], millis(latency));
            order[0]
        })
        .collect();

    // The slow target is at place 0 and the fast one at place 1. Every call
    // that explores puts the slow one first, and no other call does.
    let mut expected = vec![1; 30];
    for exploring in [3, 13, 23] {
        expected[exploring] = 0;
    }
    assert_eq!(firsts, expected);
    assert_eq!(jitter.asked(), 30);
}

#[test]
fn each_target_but_the_fastest_gets_its_turn_on_a_call_that_explores() {
    let selector = selector(Strategy::Latency);
    let targets = targets(4);
    // By speed: place 2, then 0, then 3, then 1.
    for (place, latency) in [(0, 200), (1, 900), (2, 10), (3, 500)] {
        selector.record(&targets[place], millis(latency));
    }
    // Every third call explores.
    let jitter = Script::new(&[0.5, 0.5, 0.0]);

    let orders: Vec<Vec<usize>> = (0..12).map(|_| selector.order(&targets, &jitter)).collect();

    // The others take the first place in written order, one on each call
    // that explores, and the rest follow fastest first.
    let fastest_first = vec![2, 0, 3, 1];
    let exploring = [[0, 2, 3, 1], [1, 2, 0, 3], [3, 2, 0, 1], [0, 2, 3, 1]];
    for (call, order) in orders.iter().enumerate() {
        let expected = if call % 3 == 2 {
            exploring[call / 3].to_vec()
        } else {
            fastest_first.clone()
        };
        assert_eq!(*order, expected, "call {call}");
    }
}

#[test]
fn a_call_that_explores_changes_nothing_for_a_single_target() {
    let selector = selector(Strategy::Latency);
    let all = targets(3);
    let one = &all[..1];
    selector.record(&all[0], millis(900));
    selector.record(&all[1], millis(10));
    selector.record(&all[2], millis(300));
    let explore = FixedJitter(0.0);

    for _ in 0..3 {
        assert_eq!(selector.order(one, &explore), [0]);
    }
    // The turn did not move on: the first call that explores among three
    // targets still starts with the first of the others.
    assert_eq!(selector.order(&all, &explore), [0, 1, 2]);
    assert_eq!(selector.order(&all, &explore), [2, 1, 0]);
}

#[test]
fn a_call_that_explores_puts_a_target_never_called_behind_the_one_it_chose() {
    let selector = selector(Strategy::Latency);
    let targets = targets(3);
    selector.record(&targets[0], millis(10));
    selector.record(&targets[1], millis(900));
    let explore = FixedJitter(0.0);

    // Latency order is 2 (never called), 0, 1. The others are 0 and 1.
    assert_eq!(selector.order(&targets, &STAY), [2, 0, 1]);
    assert_eq!(selector.order(&targets, &explore), [0, 2, 1]);
    assert_eq!(selector.order(&targets, &explore), [1, 2, 0]);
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
