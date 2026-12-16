//! The chain engine and the clock: retry waits, step deadlines and the
//! overall deadline, each at exactly its time. Time is paused in every test,
//! so every time read here is exact.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::time::Duration;

use routing_fake::{
    FULL, Fake, chain_config, effective, error, fail, fail_after, fail_with, id, ms, ok, ok_after,
    ordered, outcomes, providers, step, stt_chain, stt_request,
};
use speakmux_core::config::{ChainKind, ChunkingConfig, LanguageConfig, Strategy};
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::health::{Cause, State};
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

/// A retry starts exactly when the policy's wait has passed.
#[tokio::test(start_paused = true)]
async fn a_retryable_error_is_retried_after_exactly_the_policys_wait() {
    let a = Fake::new("a", [fail_after(40, ErrorKind::Timeout), ok_after(10)]);
    let b = Fake::new("b", []);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);
    let start = Instant::now();

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.value.text, "a");
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("one/m".to_owned(), "provider_timeout"),
            ("one/m".to_owned(), "ok")
        ]
    );
    // The call failed at 40 ms; the whole wait of 100 ms follows.
    assert_eq!(a.times(start), [ms(0), ms(140)]);
    assert_eq!(Instant::now() - start, ms(150));
    assert_eq!(b.calls(), 0);

    // Half of the wait with half the random part.
    let c = Fake::new("c", [fail(ErrorKind::Transport), ok()]);
    let other = routing_fake::providers(&[("three", &[&c])]);
    let chain = stt_chain(vec![ordered(&["three/m"])], &effective(), &other);
    let start = Instant::now();
    chain
        .transcribe(stt_request(), &FixedJitter(0.5))
        .await
        .unwrap();
    assert_eq!(c.times(start), [ms(0), ms(50)]);
}

#[tokio::test(start_paused = true)]
async fn a_target_gets_no_more_calls_than_the_policy_allows() {
    let a = Fake::new("a", (0..3).map(|_| fail(ErrorKind::Transport)));
    let b = Fake::new("b", [ok()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let mut config = effective();
    config.retry.max_attempts = 3;
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &config, &providers);
    let start = Instant::now();

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.attempts.len(), 4);
    // Waits of 100 ms and then 200 ms; no wait before the next target.
    assert_eq!(a.times(start), [ms(0), ms(100), ms(300)]);
    assert_eq!(b.times(start), [ms(300)]);
}

/// The provider asks for a longer wait than `max_delay_ms`: the chain does
/// not wait, and the target is set aside for the time the provider asked.
#[tokio::test(start_paused = true)]
async fn a_wait_the_provider_asked_for_is_used_only_up_to_the_longest_delay() {
    let short = error(ErrorKind::Quota).with_retry_after(ms(700));
    let long = error(ErrorKind::Quota).with_retry_after(ms(7_000));
    let a = Fake::new("a", [fail_with(short), ok(), fail_with(long)]);
    let b = Fake::new("b", [ok()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);
    let start = Instant::now();

    let waited = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(waited.value.text, "a");
    assert_eq!(a.times(start), [ms(0), ms(700)]);

    let moved_on = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(moved_on.value.text, "b");
    assert_eq!(b.times(start), [ms(700)], "no wait at all");
    assert_eq!(
        chain.state(&id("one", 0, "m"), Instant::now()),
        State::CoolingDown {
            until: start + ms(7_700),
            cause: Cause::Quota
        }
    );
}

/// A step deadline cuts a slow call at exactly its time and the chain moves
/// on.
#[tokio::test(start_paused = true)]
async fn a_step_deadline_cuts_a_slow_call_and_the_chain_moves_on() {
    let slow = Fake::new("slow", [ok_after(5_000)]);
    let never = Fake::new("never", []);
    let next = Fake::new("next", [ok_after(20)]);
    let providers = providers(&[("one", &[&slow]), ("two", &[&never]), ("three", &[&next])]);
    let steps = vec![
        step(&["one/m", "two/m"], Strategy::Ordered, Some(800)),
        ordered(&["three/m"]),
    ];
    let chain = stt_chain(steps, &effective(), &providers);
    let start = Instant::now();

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.value.text, "next");
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("one/m".to_owned(), "provider_timeout"),
            ("three/m".to_owned(), "ok")
        ]
    );
    assert_eq!(routed.attempts[0].latency, ms(800));
    assert_eq!(next.times(start), [ms(800)]);
    assert_eq!(
        never.calls(),
        0,
        "the step had no time left for its second target"
    );
    assert_eq!(
        slow.calls(),
        1,
        "no retry: it could not start before the deadline"
    );
}

#[tokio::test(start_paused = true)]
async fn a_call_that_ends_just_inside_the_step_deadline_is_not_cut() {
    let a = Fake::new("a", [ok_after(799)]);
    let providers = providers(&[("one", &[&a])]);
    let steps = vec![step(&["one/m"], Strategy::Ordered, Some(800))];
    let chain = stt_chain(steps, &effective(), &providers);

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.attempts[0].latency, ms(799));
}

/// A retry whose wait would end at the step deadline or later is not
/// started: the chain moves on at once, without waiting.
#[tokio::test(start_paused = true)]
async fn a_retry_that_cannot_start_before_the_step_deadline_is_not_waited_for() {
    let fits = Fake::new("fits", [fail_after(699, ErrorKind::Transport), ok()]);
    let providers_a = providers(&[("one", &[&fits])]);
    let steps = || {
        vec![
            step(&["one/m"], Strategy::Ordered, Some(800)),
            ordered(&["two/m"]),
        ]
    };
    let late = Fake::new("late", [fail_after(700, ErrorKind::Transport)]);
    let next = Fake::new("next", [ok()]);
    let providers_b = providers(&[("one", &[&late]), ("two", &[&next])]);
    let unused = Fake::new("unused", []);
    let providers_a = providers_a.with("two", Strategy::Ordered, vec![routing_fake::both(&unused)]);

    // Failed at 699 ms: the wait of 100 ms ends at 799 ms, inside the step.
    let chain = stt_chain(steps(), &effective(), &providers_a);
    let start = Instant::now();
    chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(fits.times(start), [ms(0), ms(799)]);

    // Failed at 700 ms: the wait would end with the step. No retry, no wait.
    let chain = stt_chain(steps(), &effective(), &providers_b);
    let start = Instant::now();
    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(routed.value.text, "next");
    assert_eq!(late.calls(), 1);
    assert_eq!(next.times(start), [ms(700)]);
}

/// No call starts once the overall deadline has passed.
#[tokio::test(start_paused = true)]
async fn the_overall_deadline_ends_the_chain_and_no_call_starts_after_it() {
    let a = Fake::new("a", [fail_after(600, ErrorKind::Auth)]);
    let slow = Fake::new("slow", [ok_after(5_000)]);
    let never = Fake::new("never", []);
    let providers = providers(&[("one", &[&a]), ("two", &[&slow]), ("three", &[&never])]);
    let steps = vec![ordered(&["one/m", "two/m"]), ordered(&["three/m"])];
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
    let start = Instant::now();

    let late = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert_eq!(Instant::now() - start, ms(1_000), "ended at the deadline");
    assert_eq!(late.code(), "provider_timeout");
    let ChainError::Deadline { attempts } = &late else {
        panic!("{late:?}");
    };
    assert_eq!(
        outcomes(attempts),
        [
            ("one/m".to_owned(), "provider_auth"),
            ("two/m".to_owned(), "provider_timeout")
        ]
    );
    assert_eq!(
        attempts[1].latency,
        ms(400),
        "cut when the chain's time ran out"
    );
    assert_eq!(
        late.to_string(),
        "the deadline of the chain passed: one/m: provider_auth, two/m: provider_timeout"
    );
    assert_eq!(never.calls(), 0);
}

/// A step that the deadline kept a request from reaching is left alone:
/// its round robin does not move.
#[tokio::test(start_paused = true)]
async fn a_step_that_is_not_reached_before_the_deadline_is_not_ordered() {
    let a = Fake::new("a", [ok_after(5_000), fail(ErrorKind::Auth)]);
    let x = Fake::new("x", [ok()]);
    let y = Fake::new("y", []);
    let providers = providers(&[("one", &[&a]), ("two", &[&x]), ("three", &[&y])]);
    let steps = vec![
        ordered(&["one/m"]),
        step(&["two/m", "three/m"], Strategy::RoundRobin, None),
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

    let late = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
    assert!(matches!(late, ChainError::Deadline { .. }), "{late:?}");

    // The second step gives its first order to this request.
    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(routed.value.text, "x");
}

/// A step never gets more than the chain has left, whatever its own
/// deadline says.
#[tokio::test(start_paused = true)]
async fn a_step_deadline_never_reaches_past_the_overall_deadline() {
    let a = Fake::new("a", [fail_after(700, ErrorKind::Auth)]);
    let slow = Fake::new("slow", [ok_after(5_000)]);
    let providers = providers(&[("one", &[&a]), ("two", &[&slow])]);
    let steps = vec![
        ordered(&["one/m"]),
        step(&["two/m"], Strategy::Ordered, Some(900)),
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
    let start = Instant::now();

    let late = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert!(matches!(late, ChainError::Deadline { .. }), "{late:?}");
    assert_eq!(Instant::now() - start, ms(1_000), "not 700 ms + 900 ms");
}

/// A step's deadline counts from the moment the step starts.
#[tokio::test(start_paused = true)]
async fn each_step_has_its_own_time() {
    let first = Fake::new("first", [ok_after(5_000)]);
    let second = Fake::new("second", [ok_after(5_000)]);
    let third = Fake::new("third", [ok_after(250)]);
    let providers = providers(&[
        ("one", &[&first]),
        ("two", &[&second]),
        ("three", &[&third]),
    ]);
    let steps = vec![
        step(&["one/m"], Strategy::Ordered, Some(300)),
        step(&["two/m"], Strategy::Ordered, Some(500)),
        step(&["three/m"], Strategy::Ordered, Some(300)),
    ];
    let chain = stt_chain(steps, &effective(), &providers);
    let start = Instant::now();

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(first.times(start), [ms(0)]);
    assert_eq!(second.times(start), [ms(300)]);
    assert_eq!(third.times(start), [ms(800)]);
    assert_eq!(routed.value.text, "third");
    let latencies: Vec<Duration> = routed
        .attempts
        .iter()
        .map(|attempt| attempt.latency)
        .collect();
    assert_eq!(latencies, [ms(300), ms(500), ms(250)]);
}

/// A cooldown ends at exactly its time. One millisecond before, the target
/// is skipped; at the time, it is called.
#[tokio::test(start_paused = true)]
async fn a_cooldown_ends_at_exactly_its_time() {
    let a = Fake::new("a", [fail(ErrorKind::Quota), ok()]);
    let b = Fake::new("b", [ok(), ok()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);
    let start = Instant::now();
    chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(
        chain.state(&id("one", 0, "m"), Instant::now()),
        State::CoolingDown {
            until: start + ms(40_000),
            cause: Cause::Quota
        }
    );

    tokio::time::advance(ms(39_999)).await;
    let skipped = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(outcomes(&skipped.attempts), [("two/m".to_owned(), "ok")]);
    assert_eq!(a.calls(), 1);

    tokio::time::advance(ms(1)).await;
    let called = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(outcomes(&called.attempts), [("one/m".to_owned(), "ok")]);
    assert_eq!(a.times(start), [ms(0), ms(40_000)]);
}
