//! The chain engine and cooldowns: a target that is cooling down is
//! skipped, and what happens when every target is. Time is paused in every
//! test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::sync::Arc;

use routing_fake::{
    FULL, Fake, effective, error, fail, fail_after, fail_with, id, ms, ok, ordered, outcomes,
    providers, stt_chain, stt_request,
};
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::health::{Cause, State};
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

/// A quota error that asks for `millis`, which is longer than the longest
/// retry wait, so the chain moves on and the target cools down that long.
fn limited(millis: u64) -> routing_fake::Answer {
    fail_with(error(ErrorKind::Quota).with_retry_after(ms(millis)))
}

/// Runs one request that every target answers with an error.
async fn fail_all(chain: &Chain) {
    chain.transcribe(stt_request(), &FULL).await.unwrap_err();
}

fn cause(chain: &Chain, provider: &str) -> Option<Cause> {
    match chain.state(&id(provider, 0, "m"), Instant::now()) {
        State::Available => None,
        State::CoolingDown { cause, .. } => Some(cause),
    }
}

#[tokio::test(start_paused = true)]
async fn a_target_that_is_cooling_down_is_skipped_without_a_call_or_a_trace_entry() {
    let a = Fake::new("a", [fail(ErrorKind::Auth)]);
    let b = Fake::new("b", [ok(), ok(), ok()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);
    let start = Instant::now();

    let first = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(first.attempts.len(), 2);
    assert_eq!(cause(&chain, "one"), Some(Cause::Auth));

    tokio::time::advance(ms(1_000)).await;
    for _ in 0..2 {
        let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();
        assert_eq!(outcomes(&routed.attempts), [("two/m".to_owned(), "ok")]);
        assert_eq!(routed.attempts[0].latency, ms(0));
    }
    assert_eq!(a.calls(), 1, "the rejected key was not called again");
    assert_eq!(
        b.times(start),
        [ms(0), ms(1_000), ms(1_000)],
        "a skip uses no time"
    );
}

/// Review focus 4: with every target cooling down, the one whose cooldown
/// ends soonest is tried, across steps.
#[tokio::test(start_paused = true)]
async fn when_every_target_is_cooling_down_the_one_that_ends_soonest_is_tried() {
    let a = Fake::new("a", [limited(9_000)]);
    let b = Fake::new("b", [limited(4_000), ok()]);
    let c = Fake::new("c", [limited(6_000)]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b]), ("three", &[&c])]);
    let steps = vec![ordered(&["one/m", "two/m"]), ordered(&["three/m"])];
    let chain = stt_chain(steps, &effective(), &providers);
    let start = Instant::now();
    fail_all(&chain).await;
    tokio::time::advance(ms(1_000)).await;

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.value.text, "b");
    assert_eq!(outcomes(&routed.attempts), [("two/m".to_owned(), "ok")]);
    assert_eq!(
        b.times(start),
        [ms(0), ms(1_000)],
        "tried at once, not when the cooldown ends"
    );
    assert_eq!((a.calls(), c.calls()), (1, 1));
    // The answer ended the cooldown of the target that gave it.
    assert_eq!(cause(&chain, "two"), None);
    assert_eq!(cause(&chain, "one"), Some(Cause::Quota));
}

/// Review focus 4: a rejected key is never the one tried, even when its
/// cooldown ends first.
#[tokio::test(start_paused = true)]
async fn a_rejected_key_is_never_the_one_tried() {
    let rejected = Fake::new("rejected", [fail(ErrorKind::Auth)]);
    let b = Fake::new("b", [limited(30_000), ok()]);
    let providers = providers(&[("one", &[&rejected]), ("two", &[&b])]);
    let mut config = effective();
    // The rejected key cools down for 5 s, the other target for 30 s.
    config.health.auth_cooldown_ms = 5_000;
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &config, &providers);
    fail_all(&chain).await;
    assert_eq!(cause(&chain, "one"), Some(Cause::Auth));
    assert_eq!(cause(&chain, "two"), Some(Cause::Quota));

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.value.text, "b");
    assert_eq!(rejected.calls(), 1);
}

/// Review focus 4: when only rejected keys are left the chain is exhausted
/// without a call.
#[tokio::test(start_paused = true)]
async fn only_rejected_keys_left_is_chain_exhausted_without_a_call() {
    let a = Fake::new("a", [fail(ErrorKind::Auth)]);
    let b = Fake::new("b", [fail(ErrorKind::Auth)]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let steps = vec![ordered(&["one/m"]), ordered(&["two/m"])];
    let chain = stt_chain(steps, &effective(), &providers);
    fail_all(&chain).await;
    let start = Instant::now();

    let exhausted = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert!(
        matches!(&exhausted, ChainError::Exhausted { attempts } if attempts.is_empty()),
        "{exhausted:?}"
    );
    assert!(exhausted.attempts().is_empty());
    assert_eq!(exhausted.code(), "chain_exhausted");
    assert_eq!(
        exhausted.to_string(),
        "no target of the chain could be tried: every key was rejected by its provider and is \
         set aside"
    );
    assert_eq!((a.calls(), b.calls()), (1, 1));
    assert_eq!(Instant::now(), start, "no waiting");
}

/// The one try has the usual retries and the usual end: when it fails too,
/// the chain is exhausted and the trace shows the calls made.
#[tokio::test(start_paused = true)]
async fn the_one_target_tried_while_cooling_down_is_retried_and_may_fail() {
    let transport = || fail(ErrorKind::Transport);
    let a = Fake::new("a", [limited(9_000)]);
    let b = Fake::new("b", [limited(4_000), transport(), transport()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);
    let start = Instant::now();
    fail_all(&chain).await;

    let exhausted = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    let ChainError::Exhausted { attempts } = &exhausted else {
        panic!("{exhausted:?}");
    };
    assert_eq!(
        outcomes(attempts),
        [
            ("two/m".to_owned(), "provider_error"),
            ("two/m".to_owned(), "provider_error")
        ]
    );
    assert_eq!(b.times(start), [ms(0), ms(0), ms(100)]);
    assert_eq!(a.calls(), 1, "only one target is tried");
}

/// The fallback rule still decides after the one try.
#[tokio::test(start_paused = true)]
async fn the_one_target_tried_while_cooling_down_can_stop_the_chain() {
    let a = Fake::new("a", [limited(4_000), fail(ErrorKind::InvalidRequest)]);
    let providers = providers(&[("one", &[&a])]);
    let chain = stt_chain(vec![ordered(&["one/m"])], &effective(), &providers);
    fail_all(&chain).await;

    let stopped = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert!(matches!(stopped, ChainError::Stopped { .. }), "{stopped:?}");
    assert_eq!(stopped.code(), "invalid_request");
}

/// One target that is available is enough: nothing that cools down is
/// tried, even when the available one fails.
#[tokio::test(start_paused = true)]
async fn a_cooling_target_is_not_tried_when_any_call_was_made() {
    let a = Fake::new("a", [limited(4_000)]);
    let b = Fake::new("b", [ok(), fail(ErrorKind::InputTooLarge)]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);
    chain.transcribe(stt_request(), &FULL).await.unwrap();

    let exhausted = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    let ChainError::Exhausted { attempts } = &exhausted else {
        panic!("{exhausted:?}");
    };
    assert_eq!(
        outcomes(attempts),
        [("two/m".to_owned(), "input_too_large")]
    );
    assert_eq!(a.calls(), 1);
}

/// One tracker for the chain: a target written in two steps is one target.
#[tokio::test(start_paused = true)]
async fn health_is_kept_per_target_for_the_whole_chain() {
    let a = Fake::new("a", [fail(ErrorKind::Auth), ok()]);
    let b: Arc<Fake> = Fake::new("b", [ok(), ok()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let steps = vec![
        ordered(&["one/m"]),
        ordered(&["one/m", "one/other", "two/m"]),
    ];
    let chain = stt_chain(steps, &effective(), &providers);

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    // `one/m` is skipped in the second step; another model of the same key
    // is another target and is called.
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("one/m".to_owned(), "provider_auth"),
            ("one/other".to_owned(), "ok")
        ]
    );
    assert_eq!(a.seen()[1].model, "other");
    assert_eq!(b.calls(), 0);
}

/// Health hears when a call began: a call that was under way when the
/// cooldown started, and fails after it has ended, does not start the next
/// one.
#[tokio::test(start_paused = true)]
async fn a_call_under_way_when_the_cooldown_started_does_not_start_another() {
    let a = Fake::new(
        "a",
        [
            fail_after(11_000, ErrorKind::Timeout),
            fail(ErrorKind::Timeout),
            fail(ErrorKind::Timeout),
        ],
    );
    let providers = providers(&[("one", &[&a])]);
    let mut config = effective();
    config.retry.enabled = false;
    config.health.failure_threshold = 1;
    let chain = stt_chain(vec![ordered(&["one/m"])], &config, &providers);
    let one = id("one", 0, "m");
    let start = Instant::now();

    // Two requests at the same time. The call of the first takes 11 s; the
    // call of the second fails at once and starts a cooldown of 10 s.
    let slow = chain.transcribe(stt_request(), &FULL);
    let quick = async {
        let failed = chain.transcribe(stt_request(), &FULL).await;
        let until = start + ms(10_000);
        let cause = Cause::Failures;
        assert_eq!(
            chain.state(&one, Instant::now()),
            State::CoolingDown { until, cause }
        );
        failed
    };
    let (slow, quick) = tokio::join!(slow, quick);
    slow.unwrap_err();
    quick.unwrap_err();

    // The slow call failed 1 s after the cooldown ended. It began before
    // the cooldown, so the target is not set aside again.
    assert_eq!(Instant::now(), start + ms(11_000));
    assert_eq!(chain.state(&one, Instant::now()), State::Available);

    // A call that begins now and fails starts the second cooldown, twice
    // the first: the slow call did not count as a repeat either.
    fail_all(&chain).await;
    let until = start + ms(11_000 + 20_000);
    let cause = Cause::Failures;
    assert_eq!(
        chain.state(&one, Instant::now()),
        State::CoolingDown { until, cause }
    );
    assert_eq!(a.times(start), [ms(0), ms(0), ms(11_000)]);
}
