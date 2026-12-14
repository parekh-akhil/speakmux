//! The chain engine and the `latency` strategy: what the selectors hear of
//! an answer and of a failure. Time is paused in every test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;
mod routing_kinds;

use routing_fake::{
    Fake, both, effective, error, fail, fail_after, fail_with, ms, ok_after, ordered, outcomes,
    providers, step, stt_chain, stt_request,
};
use routing_kinds::kinds;
use speakmux_core::config::{Effective, Strategy};
use speakmux_core::routing::chain::Providers;
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::speech::{ErrorKind, ProviderError};

/// A request that never explores.
const STAY: FixedJitter = FixedJitter(0.99);

/// Retry and health off, so that each request calls each target at most
/// once and none is skipped. The weight of the newest call is 1: an average
/// is the last time recorded.
fn plain() -> Effective {
    let mut config = effective();
    config.retry.enabled = false;
    config.health.enabled = false;
    config
}

/// A failure that is not the provider's fault does not make a measured
/// target look slow, however long the call took.
#[tokio::test(start_paused = true)]
async fn a_failure_that_is_not_the_providers_fault_leaves_the_latency_alone() {
    let a = Fake::new("a", [ok_after(300), ok_after(300), ok_after(300)]);
    let b = Fake::new(
        "b",
        [
            ok_after(100),
            fail_after(900, ErrorKind::Auth),
            ok_after(100),
        ],
    );
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(
        vec![step(&["one/m", "two/m"], Strategy::Latency, None)],
        &plain(),
        &providers,
    );

    // Neither was called: written order. Then `two` is the one not called.
    let first = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(first.value.text, "a");
    let second = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(second.value.text, "b");
    // `two` is faster and first; it fails after 900 ms and `one` answers.
    let third = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(
        outcomes(&third.attempts),
        [
            ("two/m".to_owned(), "provider_auth"),
            ("one/m".to_owned(), "ok")
        ]
    );
    assert_eq!(third.attempts[0].latency, ms(900));
    // With a weight of 1 a recorded 900 ms would put `two` last. It is first.
    let fourth = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(outcomes(&fourth.attempts), [("two/m".to_owned(), "ok")]);
}

/// A target that fails late in a step, with little of the step left, does
/// not look faster for it: the failure counts as a call of the whole time
/// of the step, and never as one shorter than the target's average.
#[tokio::test(start_paused = true)]
async fn a_failure_with_little_time_left_does_not_make_its_target_look_fast() {
    let a = Fake::new(
        "a",
        [
            ok_after(2_000),
            fail_after(50, ErrorKind::Transport),
            ok_after(2_000),
        ],
    );
    let b = Fake::new(
        "b",
        [
            ok_after(1_800),
            fail_after(2_900, ErrorKind::InputTooLarge),
            ok_after(1_800),
        ],
    );
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(
        vec![step(&["one/m", "two/m"], Strategy::Latency, Some(3_000))],
        &plain(),
        &providers,
    );

    // `one` is measured at 2000 ms and `two` at 1800 ms.
    chain.transcribe(stt_request(), &STAY).await.unwrap();
    chain.transcribe(stt_request(), &STAY).await.unwrap();
    // `two` is first and fails after 2900 ms, which is not its fault. `one`
    // has the 100 ms that are left and fails after 50 ms of them.
    let third = chain.transcribe(stt_request(), &STAY).await.unwrap_err();
    assert_eq!(
        outcomes(third.attempts()),
        [
            ("two/m".to_owned(), "input_too_large"),
            ("one/m".to_owned(), "provider_error")
        ]
    );

    // Recorded as 100 ms or 50 ms, `one` would now be first.
    let fourth = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(outcomes(&fourth.attempts), [("two/m".to_owned(), "ok")]);
    assert_eq!(a.calls(), 2);
}

/// A call that times out counts as one that took the whole time of its
/// step.
#[tokio::test(start_paused = true)]
async fn a_call_that_times_out_counts_as_slow_for_the_time_it_was_allowed() {
    let a = Fake::new(
        "a",
        [
            ok_after(100),
            fail_after(50, ErrorKind::Timeout),
            ok_after(100),
        ],
    );
    let b = Fake::new("b", (0..4).map(|_| ok_after(300)));
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(
        vec![step(&["one/m", "two/m"], Strategy::Latency, Some(1_000))],
        &plain(),
        &providers,
    );

    chain.transcribe(stt_request(), &STAY).await.unwrap();
    chain.transcribe(stt_request(), &STAY).await.unwrap();
    // `one` (100 ms) is first, and times out after 50 ms of the 1000 ms it
    // was allowed.
    let third = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(
        outcomes(&third.attempts),
        [
            ("one/m".to_owned(), "provider_timeout"),
            ("two/m".to_owned(), "ok")
        ]
    );

    // It now counts as 1000 ms, behind the 300 ms of `two`. Had the 50 ms
    // of the failed call been recorded, or nothing, it would still be first.
    let fourth = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(outcomes(&fourth.attempts), [("two/m".to_owned(), "ok")]);
    assert_eq!(a.calls(), 2);
}

/// A target that fails before it ever answered is not tried first on every
/// request: it goes behind the measured one until it answers.
#[tokio::test(start_paused = true)]
async fn a_target_that_never_answered_is_tried_after_the_measured_ones() {
    let a = Fake::new("a", [fail(ErrorKind::Auth), ok_after(100), ok_after(100)]);
    let b = Fake::new(
        "b",
        [ok_after(300), ok_after(300), fail(ErrorKind::InputTooLarge)],
    );
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(
        vec![step(&["one/m", "two/m"], Strategy::Latency, None)],
        &plain(),
        &providers,
    );

    let first = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(first.attempts.len(), 2);
    // `one` was called and has no measurement: `two` goes first.
    let second = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(outcomes(&second.attempts), [("two/m".to_owned(), "ok")]);
    assert_eq!(a.calls(), 1);

    // `two` fails, so `one` is called after all, and answers in 100 ms.
    let third = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(third.value.text, "a");
    // Now it is measured, and the faster of the two.
    let fourth = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(outcomes(&fourth.attempts), [("one/m".to_owned(), "ok")]);
}

/// A provider entry with the `latency` strategy measures each of its keys,
/// and hears of their failures too.
#[tokio::test(start_paused = true)]
async fn the_keys_of_a_provider_are_ordered_by_their_own_latency() {
    let slow = Fake::new("slow", [ok_after(300)]);
    let fast = Fake::new("fast", [ok_after(100), ok_after(100), ok_after(100)]);
    let providers =
        Providers::new().with("groq", Strategy::Latency, vec![both(&slow), both(&fast)]);
    let chain = stt_chain(vec![ordered(&["groq/a"])], &effective(), &providers);

    let mut answered = Vec::new();
    for _ in 0..4 {
        let routed = chain.transcribe(stt_request(), &STAY).await.unwrap();
        answered.push(routed.target.to_string());
    }

    // Each key once while it was never called, then the faster one.
    assert_eq!(answered, ["groq/a", "groq/a#2", "groq/a#2", "groq/a#2"]);

    let broken = Fake::new("broken", [fail(ErrorKind::InputTooLarge)]);
    let works = Fake::new("works", [ok_after(300), ok_after(300)]);
    let providers =
        Providers::new().with("groq", Strategy::Latency, vec![both(&broken), both(&works)]);
    let chain = stt_chain(vec![ordered(&["groq/a"])], &plain(), &providers);

    chain.transcribe(stt_request(), &STAY).await.unwrap();
    // The key that failed and never answered is behind the measured one.
    let second = chain.transcribe(stt_request(), &STAY).await.unwrap();
    assert_eq!(outcomes(&second.attempts), [("groq/a#2".to_owned(), "ok")]);
    assert_eq!(broken.calls(), 1);
}

/// For a step's `latency` strategy the time of a written target is the
/// average over the answers of all its keys, whichever key gave them.
#[tokio::test(start_paused = true)]
async fn a_written_target_is_measured_over_all_its_keys() {
    let quick = Fake::new("quick key", [ok_after(100)]);
    let slow = Fake::new("slow key", [ok_after(900)]);
    let other = Fake::new("other", [ok_after(300), ok_after(300)]);
    let providers = Providers::new()
        .with("one", Strategy::RoundRobin, vec![both(&quick), both(&slow)])
        .with("two", Strategy::Ordered, vec![both(&other)]);
    let mut config = plain();
    config.latency.weight = 0.5;
    let chain = stt_chain(
        vec![step(&["one/m", "two/m"], Strategy::Latency, None)],
        &config,
        &providers,
    );

    let mut answered = Vec::new();
    for _ in 0..4 {
        let routed = chain.transcribe(stt_request(), &STAY).await.unwrap();
        answered.push(routed.target.to_string());
    }

    // `one` is measured at 100 ms by its first key and `two` at 300 ms.
    // Then the second key of `one` takes 900 ms: the average of `one` is
    // 500 ms and `two` goes first. Were only the first key's answers
    // counted for `one`, it would still stand at 100 ms and go first.
    assert_eq!(answered, ["one/m", "two/m", "one/m#2", "two/m"]);
}

/// Whether a failure of `kind` with `status` is one of the provider, for
/// the `latency` strategy. Written by hand: a timeout, a connection that
/// failed and an error of the provider's server (a status of 500 or above,
/// or none) are; everything about the request, the key or the account is
/// not.
fn providers_fault(kind: ErrorKind) -> Vec<(Option<u16>, bool)> {
    match kind {
        ErrorKind::Timeout | ErrorKind::Transport => vec![(None, true), (Some(400), true)],
        ErrorKind::Upstream => vec![
            (None, true),
            (Some(400), false),
            (Some(499), false),
            (Some(500), true),
            (Some(503), true),
        ],
        ErrorKind::Auth
        | ErrorKind::Quota
        | ErrorKind::UnsupportedCapability
        | ErrorKind::UnsupportedLanguage
        | ErrorKind::UnsupportedFormat
        | ErrorKind::InputTooLarge
        | ErrorKind::InvalidRequest
        | ErrorKind::InvalidResponse => vec![(None, false), (Some(503), false)],
    }
}

/// Every kind of error: the ones that are the provider's fault make a fast
/// target slow, and no other does.
#[tokio::test(start_paused = true)]
async fn only_a_failure_that_is_the_providers_fault_changes_the_latency() {
    for kind in kinds() {
        for (status, fault) in providers_fault(kind) {
            let failure: ProviderError = match status {
                Some(status) => error(kind).with_status(status),
                None => error(kind),
            };
            let a = Fake::new("a", [ok_after(100), fail_with(failure), ok_after(100)]);
            let b = Fake::new("b", (0..3).map(|_| ok_after(300)));
            let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
            let chain = stt_chain(
                vec![step(&["one/m", "two/m"], Strategy::Latency, None)],
                &plain(),
                &providers,
            );
            // Both get measured: `one` at 100 ms, `two` at 300 ms.
            chain.transcribe(stt_request(), &STAY).await.unwrap();
            chain.transcribe(stt_request(), &STAY).await.unwrap();

            // `one` is first and fails. An invalid request stops the chain;
            // after any other error `two` answers.
            let _ = chain.transcribe(stt_request(), &STAY).await;
            assert_eq!(a.calls(), 2, "{kind:?} {status:?}");

            let next = chain.transcribe(stt_request(), &STAY).await.unwrap();
            let first = if fault { "two/m" } else { "one/m" };
            assert_eq!(
                outcomes(&next.attempts),
                [(first.to_owned(), "ok")],
                "{kind:?} {status:?}"
            );
        }
    }
}
