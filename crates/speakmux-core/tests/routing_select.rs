//! The selector: the `ordered` and `round_robin` strategies, and what holds
//! for the order of every strategy.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_select_common;

use routing_select_common::{STAY, Script, is_permutation, millis, selector, targets};
use speakmux_core::config::Strategy;
use speakmux_core::routing::time::FixedJitter;

/// A jitter value that explores, whatever `explore_one_in` is.
const EXPLORE: FixedJitter = FixedJitter(0.0);

#[test]
fn ordered_gives_the_written_order_on_every_call() {
    let selector = selector(Strategy::Ordered);
    let targets = targets(4);
    let jitter = Script::new(&[0.0]);

    for _ in 0..5 {
        assert_eq!(selector.order(&targets, &jitter), [0, 1, 2, 3]);
    }
    assert_eq!(jitter.asked(), 0);
}

#[test]
fn ordered_keeps_nothing_of_what_is_recorded() {
    let selector = selector(Strategy::Ordered);
    let targets = targets(3);

    selector.record(&targets[2], millis(1));
    selector.record(&targets[0], millis(900));
    selector.record_failure(&targets[0], millis(5_000), true);
    selector.record_failure(&targets[1], millis(5_000), false);

    assert_eq!(selector.order(&targets, &EXPLORE), [0, 1, 2]);
    assert_eq!(selector.measured(), 0);
    assert_eq!(selector.tracked(), 0);
}

#[test]
fn round_robin_starts_one_place_further_on_each_call() {
    let selector = selector(Strategy::RoundRobin);
    let targets = targets(3);
    let jitter = Script::new(&[0.0]);

    let orders: Vec<Vec<usize>> = (0..7).map(|_| selector.order(&targets, &jitter)).collect();

    assert_eq!(
        orders,
        [
            [0, 1, 2],
            [1, 2, 0],
            [2, 0, 1],
            [0, 1, 2],
            [1, 2, 0],
            [2, 0, 1],
            [0, 1, 2]
        ]
    );
    assert_eq!(jitter.asked(), 0);
}

#[test]
fn round_robin_keeps_nothing_of_what_is_recorded() {
    let selector = selector(Strategy::RoundRobin);
    let targets = targets(2);

    selector.record(&targets[1], millis(1));
    selector.record(&targets[0], millis(900));
    selector.record_failure(&targets[0], millis(5_000), true);
    selector.record_failure(&targets[1], millis(5_000), false);

    assert_eq!(selector.order(&targets, &STAY), [0, 1]);
    assert_eq!(selector.order(&targets, &STAY), [1, 0]);
    assert_eq!(selector.measured(), 0);
    assert_eq!(selector.tracked(), 0);
}

#[test]
fn round_robin_from_several_threads_starts_at_each_place_equally_often() {
    const THREADS: usize = 8;
    const CALLS: usize = 300;
    let selector = selector(Strategy::RoundRobin);
    let targets = targets(3);

    let firsts: Vec<usize> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..THREADS)
            .map(|_| {
                scope.spawn(|| {
                    (0..CALLS)
                        .map(|_| {
                            let order = selector.order(&targets, &STAY);
                            assert!(is_permutation(&order, 3), "{order:?}");
                            order[0]
                        })
                        .collect::<Vec<usize>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });

    for place in 0..3 {
        let starts = firsts.iter().filter(|first| **first == place).count();
        assert_eq!(starts, THREADS * CALLS / 3, "place {place}");
    }
}

#[test]
fn every_order_holds_each_place_exactly_once() {
    let jitter = Script::new(&[0.0, 0.5, 0.95, 0.05, 1.0]);
    for strategy in Strategy::ALL {
        for count in 0..7 {
            let selector = selector(strategy);
            let targets = targets(count);
            for round in 0..25 {
                let order = selector.order(&targets, &jitter);
                assert!(
                    is_permutation(&order, count),
                    "{strategy:?} {count} {order:?}"
                );
                if count > 0 {
                    let measured = (round * 7) % count;
                    selector.record(&targets[measured], millis(13 * round as u64 % 40));
                    let failed = (round * 5) % count;
                    selector.record_failure(&targets[failed], millis(700), round % 2 == 0);
                }
            }
        }
    }
}

#[test]
fn an_empty_list_and_a_list_of_one() {
    for strategy in Strategy::ALL {
        let selector = selector(strategy);
        let one = targets(1);

        for jitter in [STAY, EXPLORE] {
            assert_eq!(selector.order(&[], &jitter), [0_usize; 0]);
            assert_eq!(selector.order(&one, &jitter), [0]);
        }
        selector.record(&one[0], millis(5));
        assert_eq!(selector.order(&one, &STAY), [0]);
        assert_eq!(selector.order(&[], &EXPLORE), [0_usize; 0]);
    }
}

#[test]
fn an_empty_list_does_not_move_round_robin_on() {
    let selector = selector(Strategy::RoundRobin);
    let targets = targets(3);

    assert_eq!(selector.order(&targets, &STAY), [0, 1, 2]);
    assert_eq!(selector.order(&[], &STAY), [0_usize; 0]);
    assert_eq!(selector.order(&targets, &STAY), [1, 2, 0]);
}

#[test]
fn a_selector_is_shared_between_threads() {
    fn shared<T: Send + Sync>(_: &T) {}
    let selector = selector(Strategy::Latency);
    shared(&selector);
    let targets = targets(4);

    std::thread::scope(|scope| {
        for worker in 0..8_u64 {
            let (selector, targets) = (&selector, &targets);
            scope.spawn(move || {
                for call in 0..200_u64 {
                    let order = selector.order(targets, &FixedJitter(0.5));
                    assert!(is_permutation(&order, 4), "{order:?}");
                    selector.record(&targets[order[0]], millis(worker + call % 7));
                    selector.record_failure(&targets[order[3]], millis(50), call % 2 == 0);
                }
            });
        }
    });

    assert_eq!(selector.tracked(), 4);
}
