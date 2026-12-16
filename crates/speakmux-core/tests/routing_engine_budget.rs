//! The chain engine and the time a call is given: no call starts at or
//! after a deadline, even when a retry wait ends a little late; a call that
//! got only what an earlier call left of its step is not held against its
//! target; and the one try of a chain whose targets all cool down has the
//! time of its own step. Time is paused in every test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::time::Duration;

use routing_fake::{
    FULL, Fake, chain_config, effective, error, fail_after, fail_with, id, ms, ok_after, ordered,
    outcomes, providers, step, stt_chain, stt_request,
};
use speakmux_core::config::{ChainKind, ChunkingConfig, LanguageConfig, Strategy};
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::health::{Cause, State};
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::routing::trace::{Attempt, ChainError};
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

/// A wait of 99.95 ms from a base delay of 100 ms: shorter than the 100 ms
/// left after a failure at 700 ms of 800 ms, so the retry policy grants it.
/// A tokio timer ends on the next whole millisecond, so the wait is over at
/// 800 ms, with the deadline.
const JUST_UNDER: FixedJitter = FixedJitter(0.9995);

fn latencies(attempts: &[Attempt]) -> Vec<Duration> {
    attempts.iter().map(|attempt| attempt.latency).collect()
}

/// A retry wait that ends with the step is no retry: the target is not
/// called with no time at all, nothing is recorded for a call that was not
/// made, and the chain moves on.
#[tokio::test(start_paused = true)]
async fn a_retry_whose_wait_ends_with_the_step_is_not_made() {
    let a = Fake::new("a", [fail_after(700, ErrorKind::Transport), ok_after(50)]);
    let b = Fake::new("b", [ok_after(20)]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let steps = vec![
        step(&["one/m"], Strategy::Ordered, Some(800)),
        ordered(&["two/m"]),
    ];
    let mut config = effective();
    config.health.failure_threshold = 2;
    let chain = stt_chain(steps, &config, &providers);
    let start = Instant::now();

    let routed = chain.transcribe(stt_request(), &JUST_UNDER).await.unwrap();

    assert_eq!(a.calls(), 1, "no call at the deadline");
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("one/m".to_owned(), "provider_error"),
            ("two/m".to_owned(), "ok")
        ]
    );
    assert_eq!(latencies(&routed.attempts), [ms(700), ms(20)]);
    assert_eq!(b.times(start), [ms(800)], "the wait was granted and made");
    // One failure of the two that start a cooldown: no second one was
    // counted for a call that had no time.
    assert_eq!(
        chain.state(&id("one", 0, "m"), Instant::now()),
        State::Available
    );
}

/// The same at the chain's deadline. A provider that answers at once would
/// even succeed there if it were called.
#[tokio::test(start_paused = true)]
async fn a_retry_whose_wait_ends_with_the_chain_is_not_made() {
    let a = Fake::new("a", [fail_after(700, ErrorKind::Transport), ok_after(0)]);
    let b = Fake::new("b", []);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let config = chain_config(ChainKind::Stt, 800, vec![ordered(&["one/m", "two/m"])]);
    let chain = Chain::new(
        "test",
        &config,
        &effective(),
        &providers,
        ChunkingConfig::default(),
        LanguageConfig::default(),
    )
    .unwrap();
    let start = Instant::now();

    let late = chain
        .transcribe(stt_request(), &JUST_UNDER)
        .await
        .unwrap_err();

    assert_eq!(Instant::now() - start, ms(800));
    let ChainError::Deadline { attempts } = &late else {
        panic!("{late:?}");
    };
    assert_eq!(outcomes(attempts), [("one/m".to_owned(), "provider_error")]);
    assert_eq!(latencies(attempts), [ms(700)]);
    assert_eq!((a.calls(), b.calls()), (1, 0));
}

/// The first target of a step fails slowly and leaves the second one 10 ms
/// of the step's 800 ms. The second target is healthy and answers in 200 ms
/// whenever it has the time. Being cut after 10 ms says nothing about it:
/// it is never set aside.
#[tokio::test(start_paused = true)]
async fn a_call_cut_after_what_another_left_of_the_step_is_not_held_against_its_target() {
    let a = Fake::new("a", (0..20).map(|_| fail_after(790, ErrorKind::Transport)));
    let b = Fake::new("b", (0..20).map(|_| ok_after(200)));
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let steps = vec![step(&["one/m", "two/m"], Strategy::Ordered, Some(800))];
    let chain = stt_chain(steps, &effective(), &providers);
    let start = Instant::now();

    let mut answered = Vec::new();
    for request in 0..20_u64 {
        tokio::time::sleep_until(start + ms(2_000 * request)).await;
        match chain.transcribe(stt_request(), &FULL).await {
            Ok(routed) => {
                assert_eq!(routed.value.text, "b");
                answered.push(request);
            }
            Err(exhausted) => assert_eq!(
                outcomes(exhausted.attempts()),
                [
                    ("one/m".to_owned(), "provider_error"),
                    ("two/m".to_owned(), "provider_timeout")
                ]
            ),
        }
        assert_eq!(
            chain.state(&id("two", 0, "m"), Instant::now()),
            State::Available,
            "request {request}"
        );
    }

    // The first target is set aside after its third failure, at 4.79 s for
    // 10 s, again at 16.79 s for 20 s and at 38.79 s. While it is, the
    // second target has the whole step and answers.
    let expected: Vec<u64> = (3..=7).chain(9..=18).collect();
    assert_eq!(answered, expected);
    assert_eq!((a.calls(), b.calls()), (5, 20));
}

/// Most of the step's time is still not all of it: a call that got 700 ms
/// of 800 ms and was cut is not counted either.
#[tokio::test(start_paused = true)]
async fn a_call_cut_after_most_of_the_time_of_its_step_is_not_counted() {
    let a = Fake::new(
        "a",
        (0..5).map(|_| fail_after(100, ErrorKind::InputTooLarge)),
    );
    let b = Fake::new("b", (0..5).map(|_| ok_after(5_000)));
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let steps = vec![step(&["one/m", "two/m"], Strategy::Ordered, Some(800))];
    let chain = stt_chain(steps, &effective(), &providers);

    for _ in 0..5 {
        let exhausted = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
        assert_eq!(latencies(exhausted.attempts()), [ms(100), ms(700)]);
    }

    assert_eq!(
        chain.state(&id("two", 0, "m"), Instant::now()),
        State::Available
    );
    assert_eq!(b.calls(), 5);
}

/// A call that had the whole time of its step and was cut does count.
#[tokio::test(start_paused = true)]
async fn a_call_cut_after_the_whole_time_of_its_step_counts_as_a_failure() {
    let slow = Fake::new("slow", (0..3).map(|_| ok_after(5_000)));
    let next = Fake::new("next", (0..4).map(|_| ok_after(20)));
    let providers = providers(&[("one", &[&slow]), ("two", &[&next])]);
    let steps = vec![
        step(&["one/m"], Strategy::Ordered, Some(800)),
        ordered(&["two/m"]),
    ];
    let chain = stt_chain(steps, &effective(), &providers);
    let one = id("one", 0, "m");

    for _ in 0..2 {
        chain.transcribe(stt_request(), &FULL).await.unwrap();
        assert_eq!(chain.state(&one, Instant::now()), State::Available);
    }
    let third = Instant::now();
    chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(
        chain.state(&one, Instant::now()),
        State::CoolingDown {
            until: third + ms(800) + ms(10_000),
            cause: Cause::Failures
        }
    );
    let fourth = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(outcomes(&fourth.attempts), [("two/m".to_owned(), "ok")]);
    assert_eq!(slow.calls(), 3);
}

/// The whole time of a step is what the step had when it started. A second
/// step without a deadline of its own has what the first left of the
/// chain's: a target that hangs for all of that is counted, and set aside
/// at the third time.
#[tokio::test(start_paused = true)]
async fn a_hang_in_a_later_step_that_has_the_rest_of_the_chain_is_counted() {
    let quick = Fake::new(
        "quick",
        (0..4).map(|_| fail_after(100, ErrorKind::InputTooLarge)),
    );
    let hangs = Fake::new("hangs", (0..3).map(|_| ok_after(5_000)));
    let providers = providers(&[("one", &[&quick]), ("two", &[&hangs])]);
    let steps = vec![
        step(&["one/m"], Strategy::Ordered, Some(200)),
        ordered(&["two/m"]),
    ];
    let config = chain_config(ChainKind::Stt, 1_000, steps);
    let chain = Chain::new(
        "test",
        &config,
        &effective(),
        &providers,
        ChunkingConfig::default(),
        LanguageConfig::default(),
    )
    .unwrap();
    let two = id("two", 0, "m");

    for _ in 0..2 {
        let late = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
        // Cut after the 900 ms the chain had left when the step started.
        assert_eq!(latencies(late.attempts()), [ms(100), ms(900)]);
        assert_eq!(chain.state(&two, Instant::now()), State::Available);
    }
    let third = Instant::now();
    chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert_eq!(
        chain.state(&two, Instant::now()),
        State::CoolingDown {
            until: third + ms(1_000) + ms(10_000),
            cause: Cause::Failures
        }
    );
    let fourth = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
    assert_eq!(
        outcomes(fourth.attempts()),
        [("one/m".to_owned(), "input_too_large")]
    );
    assert_eq!(hangs.calls(), 3);
}

/// The same for the `latency` strategy: a target that was cut after what
/// another left of the step was not tried in earnest. It stays a target
/// that was never called and is tried first on the next request.
#[tokio::test(start_paused = true)]
async fn a_call_cut_after_what_another_left_teaches_the_latency_strategy_nothing() {
    let measured = Fake::new("measured", [ok_after(300)]);
    let slow = Fake::new("slow", [fail_after(790, ErrorKind::Transport)]);
    let victim = Fake::new("victim", [ok_after(200), ok_after(200)]);
    let providers = providers(&[
        ("measured", &[&measured]),
        ("slow", &[&slow]),
        ("victim", &[&victim]),
    ]);
    let targets = ["measured/m", "slow/m", "victim/m"];
    let mut config = effective();
    config.retry.enabled = false;
    config.health.enabled = false;
    let chain = stt_chain(
        vec![step(&targets, Strategy::Latency, Some(800))],
        &config,
        &providers,
    );
    // A fraction that never explores.
    let stay = FixedJitter(0.99);

    let first = chain.transcribe(stt_request(), &stay).await.unwrap();
    assert_eq!(first.value.text, "measured");
    // The two that were never called come first: one fails after 790 ms,
    // and the other is cut 10 ms later.
    let second = chain.transcribe(stt_request(), &stay).await.unwrap_err();
    assert_eq!(
        outcomes(second.attempts()),
        [
            ("slow/m".to_owned(), "provider_error"),
            ("victim/m".to_owned(), "provider_timeout")
        ]
    );

    let third = chain.transcribe(stt_request(), &stay).await.unwrap();

    assert_eq!(outcomes(&third.attempts), [("victim/m".to_owned(), "ok")]);
}

/// When every target is cooling down, the one that is tried after all has
/// the time of its own step, not the chain's 60 s.
#[tokio::test(start_paused = true)]
async fn the_one_target_tried_while_cooling_down_has_the_time_of_its_step() {
    let limited = error(ErrorKind::Quota).with_retry_after(ms(4_000));
    let a = Fake::new("a", [fail_with(limited), ok_after(5_000)]);
    let providers = providers(&[("one", &[&a])]);
    let steps = vec![step(&["one/m"], Strategy::Ordered, Some(800))];
    let chain = stt_chain(steps, &effective(), &providers);
    chain.transcribe(stt_request(), &FULL).await.unwrap_err();
    let start = Instant::now();

    let cut = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert_eq!(
        outcomes(cut.attempts()),
        [("one/m".to_owned(), "provider_timeout")]
    );
    assert_eq!(latencies(cut.attempts()), [ms(800)]);
    assert_eq!(Instant::now() - start, ms(800));
}
