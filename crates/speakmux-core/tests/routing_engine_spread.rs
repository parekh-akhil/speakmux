//! The chain engine and spreading: a written target's credentials are
//! ordered only when a request reaches that written target, so a round robin
//! among targets and one among keys spread together, and a `latency`
//! strategy asks for no more random fractions than it uses. Time is paused
//! in every test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::sync::Arc;

use routing_fake::{
    Counting, FULL, Fake, both, effective, fail, ok, ok_after, step, stt_chain, stt_request,
};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::Providers;
use speakmux_core::speech::ErrorKind;

/// `count` keys that answer `calls` times each.
fn keys(count: usize, calls: usize) -> Vec<Arc<Fake>> {
    (0..count)
        .map(|_| Fake::new("key", (0..calls).map(|_| ok())))
        .collect()
}

/// Sends `requests` requests through one step of `written` written targets,
/// each a provider entry of its own with `credentials` keys, with
/// `round_robin` among the targets and among the keys of each. Every call
/// answers, so each request makes one call. Gives the number of calls each
/// key of each written target got.
async fn first_calls(written: usize, credentials: usize, requests: usize) -> Vec<Vec<usize>> {
    let names: Vec<String> = (0..written).map(|place| format!("entry-{place}")).collect();
    let fakes: Vec<Vec<Arc<Fake>>> = names.iter().map(|_| keys(credentials, requests)).collect();
    let providers = names
        .iter()
        .zip(&fakes)
        .fold(Providers::new(), |providers, (name, fakes)| {
            let built = fakes.iter().map(both).collect();
            providers.with(name, Strategy::RoundRobin, built)
        });
    let targets: Vec<String> = names.iter().map(|name| format!("{name}/m")).collect();
    let targets: Vec<&str> = targets.iter().map(String::as_str).collect();
    let chain = stt_chain(
        vec![step(&targets, Strategy::RoundRobin, None)],
        &effective(),
        &providers,
    );

    for _ in 0..requests {
        let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();
        assert_eq!(routed.attempts.len(), 1);
    }

    fakes
        .iter()
        .map(|keys| keys.iter().map(|key| key.calls()).collect())
        .collect()
}

/// Two written targets of two keys each, 1200 requests: every pair of
/// target and key gets the first call 300 times. Were every written
/// target's keys ordered on every request, reached or not, the counts would
/// be 600, 0, 0, 600.
#[tokio::test(start_paused = true)]
async fn round_robin_at_both_levels_spreads_over_two_targets_of_two_keys() {
    assert_eq!(first_calls(2, 2, 1_200).await, [[300, 300], [300, 300]]);
}

#[tokio::test(start_paused = true)]
async fn round_robin_at_both_levels_spreads_over_three_targets_of_three_keys() {
    // 900 requests are 100 times round the 9 pairs.
    assert_eq!(first_calls(3, 3, 900).await, [[100; 3]; 3]);
}

#[tokio::test(start_paused = true)]
async fn round_robin_at_both_levels_spreads_over_two_targets_of_four_keys() {
    // 800 requests are 100 times round the 8 pairs.
    assert_eq!(first_calls(2, 4, 800).await, [[100; 4]; 2]);
}

/// The second written target of an `ordered` step is reached on every
/// second request. Its round robin moves only then, so both of its keys are
/// used.
#[tokio::test(start_paused = true)]
async fn the_keys_of_a_target_reached_now_and_then_are_used_equally() {
    let requests = 400;
    let answers = (0..requests).map(|request| match request % 2 {
        0 => ok(),
        _ => fail(ErrorKind::InputTooLarge),
    });
    let first = Fake::new("first", answers);
    let second = keys(2, requests);
    let providers = Providers::new()
        .with("a", Strategy::Ordered, vec![both(&first)])
        .with("b", Strategy::RoundRobin, second.iter().map(both).collect());
    let chain = stt_chain(
        vec![step(&["a/m", "b/m"], Strategy::Ordered, None)],
        &effective(),
        &providers,
    );

    for _ in 0..requests {
        chain.transcribe(stt_request(), &FULL).await.unwrap();
    }

    assert_eq!(first.calls(), 400);
    assert_eq!([second[0].calls(), second[1].calls()], [100, 100]);
}

/// A written target that the step has no time left for is not reached: its
/// round robin stays where it is.
#[tokio::test(start_paused = true)]
async fn the_keys_of_a_target_the_step_had_no_time_for_are_not_ordered() {
    let first = Fake::new("first", [ok_after(5_000), fail(ErrorKind::InputTooLarge)]);
    let second = keys(2, 1);
    let providers = Providers::new()
        .with("a", Strategy::Ordered, vec![both(&first)])
        .with("b", Strategy::RoundRobin, second.iter().map(both).collect());
    let chain = stt_chain(
        vec![step(&["a/m", "b/m"], Strategy::Ordered, Some(800))],
        &effective(),
        &providers,
    );

    // The first target takes the whole step and is cut.
    let cut = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
    assert_eq!(cut.attempts().len(), 1);

    // The second target gives its first order to the request that gets to
    // it: its first key answers.
    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(routed.target.to_string(), "b/m");
    assert_eq!([second[0].calls(), second[1].calls()], [1, 0]);
}

/// A `latency` strategy draws one fraction each time it gives an order. A
/// request that the first written target answers needs two orders: the
/// step's, and the one among the keys of that written target. The keys of
/// the written target it never reaches are not ordered.
#[tokio::test(start_paused = true)]
async fn a_latency_order_is_asked_for_only_where_a_request_gets_to() {
    let requests = 10;
    let one = keys(2, requests);
    let two = keys(2, requests);
    let providers = Providers::new()
        .with("one", Strategy::Latency, one.iter().map(both).collect())
        .with("two", Strategy::Latency, two.iter().map(both).collect());
    let chain = stt_chain(
        vec![step(&["one/m", "two/m"], Strategy::Latency, None)],
        &effective(),
        &providers,
    );
    // A fraction that never explores.
    let jitter = Counting::new(0.99);

    for _ in 0..requests {
        let routed = chain.transcribe(stt_request(), &jitter).await.unwrap();
        assert_eq!(routed.attempts.len(), 1);
    }

    // Two fractions for each of the 10 requests, not three.
    assert_eq!(jitter.asked(), 20);
}
