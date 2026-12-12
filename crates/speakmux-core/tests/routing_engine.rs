//! The chain engine: a request goes through the steps and targets of a
//! chain, and the answer says what happened. Time is paused in every test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::sync::Arc;
use std::time::Duration;

use routing_fake::{
    FULL, Fake, RAW, both, effective, error, fail, fail_after, fail_with, id, ms, ok, ok_after,
    ordered, outcomes, providers, step, stt_chain, stt_request,
};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::{Chain, Providers};
use speakmux_core::routing::health::State;
use speakmux_core::routing::trace::{Attempt, ChainError};
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

#[tokio::test(start_paused = true)]
async fn the_first_target_answers() {
    let a = Fake::new("a", [ok_after(30)]);
    let b = Fake::new("b", []);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(
        vec![ordered(&["one/m1", "two/m2"])],
        &effective(),
        &providers,
    );

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.value.text, "a");
    assert_eq!(routed.target, id("one", 0, "m1"));
    assert_eq!(
        routed.attempts,
        [Attempt {
            target: id("one", 0, "m1"),
            outcome: Ok(()),
            latency: ms(30),
        }]
    );
    assert_eq!(
        a.seen()[0].model,
        "m1",
        "the target's model, not the request's"
    );
    assert_eq!(b.calls(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_failure_moves_on_to_the_next_target_of_the_step() {
    let a = Fake::new("a", [fail_after(20, ErrorKind::Auth)]);
    let b = Fake::new("b", [ok_after(50)]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(
        vec![ordered(&["one/m1", "two/m2"])],
        &effective(),
        &providers,
    );
    let start = Instant::now();

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.value.text, "b");
    assert_eq!(routed.target, id("two", 0, "m2"));
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("one/m1".to_owned(), "provider_auth"),
            ("two/m2".to_owned(), "ok")
        ]
    );
    assert_eq!(routed.attempts[0].latency, ms(20));
    assert_eq!(routed.attempts[1].latency, ms(50));
    assert_eq!(b.times(start), [ms(20)], "no wait before moving on");
    assert_eq!(b.seen()[0].model, "m2");
}

#[tokio::test(start_paused = true)]
async fn a_step_that_fails_as_a_whole_moves_on_to_the_next_step() {
    let a = Fake::new("a", [fail(ErrorKind::InputTooLarge)]);
    let b = Fake::new("b", [fail(ErrorKind::UnsupportedFormat)]);
    let c = Fake::new("c", [ok()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b]), ("three", &[&c])]);
    let steps = vec![ordered(&["one/m", "two/m"]), ordered(&["three/local"])];
    let chain = stt_chain(steps, &effective(), &providers);

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.value.text, "c");
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("one/m".to_owned(), "input_too_large"),
            ("two/m".to_owned(), "unsupported_format"),
            ("three/local".to_owned(), "ok")
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn an_invalid_request_stops_the_chain_with_the_providers_error() {
    let a = Fake::new(
        "a",
        [fail(ErrorKind::Transport), fail(ErrorKind::Transport)],
    );
    let b = Fake::new("b", [fail(ErrorKind::InvalidRequest)]);
    let c = Fake::new("c", []);
    let providers = providers(&[("one", &[&a]), ("two", &[&b]), ("three", &[&c])]);
    let chain = stt_chain(
        vec![ordered(&["one/m", "two/m"]), ordered(&["three/m"])],
        &effective(),
        &providers,
    );

    let stopped = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert_eq!(stopped.code(), "invalid_request");
    let ChainError::Stopped { error, attempts } = &stopped else {
        panic!("{stopped:?}");
    };
    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert_eq!(
        outcomes(attempts),
        [
            ("one/m".to_owned(), "provider_error"),
            ("one/m".to_owned(), "provider_error"),
            ("two/m".to_owned(), "invalid_request")
        ]
    );
    assert_eq!(stopped.to_string(), RAW, "the provider's own message");
    assert_eq!(c.calls(), 0);
}

/// A target that answers an invalid request with status 404 does not know
/// the model or the path it was sent. The chain moves on to the next target
/// without a retry, and the target is not set aside for it.
#[tokio::test(start_paused = true)]
async fn a_target_that_does_not_know_its_model_is_passed_over() {
    let not_found = || fail_with(error(ErrorKind::InvalidRequest).with_status(404));
    let a = Fake::new("a", [not_found(), not_found(), not_found()]);
    let b = Fake::new("b", [ok(), ok(), ok()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(
        vec![ordered(&["one/retired", "two/m"])],
        &effective(),
        &providers,
    );

    // Three times, the failure threshold of this configuration.
    for _ in 0..3 {
        let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

        assert_eq!(routed.value.text, "b");
        assert_eq!(routed.target, id("two", 0, "m"));
        assert_eq!(
            outcomes(&routed.attempts),
            [
                ("one/retired".to_owned(), "invalid_request"),
                ("two/m".to_owned(), "ok")
            ]
        );
    }
    assert_eq!(a.seen()[0].model, "retired");
    assert_eq!(
        chain.state(&id("one", 0, "retired"), Instant::now()),
        State::Available
    );
}

/// When the only target does not know its model the chain has run out: the
/// request was not refused as wrong.
#[tokio::test(start_paused = true)]
async fn a_chain_whose_only_target_does_not_know_its_model_ran_out() {
    let a = Fake::new(
        "a",
        [fail_with(error(ErrorKind::InvalidRequest).with_status(404))],
    );
    let providers = providers(&[("one", &[&a])]);
    let chain = stt_chain(vec![ordered(&["one/retired"])], &effective(), &providers);

    let exhausted = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert_eq!(exhausted.code(), "chain_exhausted");
    let ChainError::Exhausted { attempts } = &exhausted else {
        panic!("{exhausted:?}");
    };
    assert_eq!(
        outcomes(attempts),
        [("one/retired".to_owned(), "invalid_request")]
    );
    assert_eq!(a.calls(), 1);
}

/// An invalid request with any other status is the request's own fault and
/// stops the chain at the first target.
#[tokio::test(start_paused = true)]
async fn a_request_a_target_calls_wrong_stops_at_that_target() {
    for status in [400, 422] {
        let a = Fake::new(
            "a",
            [fail_with(
                error(ErrorKind::InvalidRequest).with_status(status),
            )],
        );
        let b = Fake::new("b", []);
        let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
        let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);

        let stopped = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

        assert_eq!(stopped.code(), "invalid_request");
        let ChainError::Stopped { error, attempts } = &stopped else {
            panic!("{stopped:?}");
        };
        assert_eq!(error.status(), Some(status));
        assert_eq!(
            outcomes(attempts),
            [("one/m".to_owned(), "invalid_request")]
        );
        assert_eq!((a.calls(), b.calls()), (1, 0));
    }
}

/// The message of a chain that ran out lists each attempt's target and
/// code, and nothing a provider said.
#[tokio::test(start_paused = true)]
async fn a_chain_that_ran_out_lists_targets_and_codes_and_nothing_else() {
    let key_1 = Fake::new("key 1", [fail(ErrorKind::Auth)]);
    let key_2 = Fake::new("key 2", [fail(ErrorKind::Quota)]);
    let b = Fake::new("b", [fail(ErrorKind::Timeout), fail(ErrorKind::Upstream)]);
    let providers = providers(&[("groq", &[&key_1, &key_2]), ("deepgram", &[&b])]);
    let steps = vec![
        ordered(&["groq/whisper-large-v3"]),
        ordered(&["deepgram/nova-3"]),
    ];
    let chain = stt_chain(steps, &effective(), &providers);

    let exhausted = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert_eq!(exhausted.code(), "chain_exhausted");
    let ChainError::Exhausted { attempts } = &exhausted else {
        panic!("{exhausted:?}");
    };
    assert_eq!(attempts.len(), 4);
    assert_eq!(exhausted.attempts(), attempts);
    let message = exhausted.to_string();
    assert_eq!(
        message,
        "every target of the chain failed: groq/whisper-large-v3: provider_auth, \
         groq/whisper-large-v3#2: provider_quota, deepgram/nova-3: provider_timeout, \
         deepgram/nova-3: provider_error"
    );
    for hidden in ["raw upstream", "sk-live", "http", "example.test", "key="] {
        assert!(!message.contains(hidden), "{message}");
        assert!(!format!("{attempts:?}").contains(hidden));
    }
}

/// A step `[groq/a, deepgram/b]` where `groq` holds two keys: a failure
/// goes to the next key of the same provider before the next written
/// target.
#[tokio::test(start_paused = true)]
async fn the_keys_of_a_provider_are_tried_before_the_next_written_target() {
    let key_1 = Fake::new("key 1", [fail(ErrorKind::Auth), ok()]);
    let key_2 = Fake::new("key 2", [fail(ErrorKind::Quota), ok()]);
    let other = Fake::new("other", [ok()]);
    let providers = Providers::new()
        .with(
            "groq",
            Strategy::RoundRobin,
            vec![both(&key_1), both(&key_2)],
        )
        .with("deepgram", Strategy::Ordered, vec![both(&other)]);
    let mut off = effective();
    off.health.enabled = false;
    let chain = stt_chain(vec![ordered(&["groq/a", "deepgram/b"])], &off, &providers);
    assert_eq!(
        chain.targets(),
        [vec![
            id("groq", 0, "a"),
            id("groq", 1, "a"),
            id("deepgram", 0, "b")
        ]]
    );

    let first = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(
        outcomes(&first.attempts),
        [
            ("groq/a".to_owned(), "provider_auth"),
            ("groq/a#2".to_owned(), "provider_quota"),
            ("deepgram/b".to_owned(), "ok")
        ]
    );

    // The provider's round robin starts one key further on the next request.
    let second = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(outcomes(&second.attempts), [("groq/a#2".to_owned(), "ok")]);
    assert_eq!(second.target, id("groq", 1, "a"));
}

/// Health hears of every outcome: failures count toward the threshold and a
/// success in between starts the count again.
#[tokio::test(start_paused = true)]
async fn health_is_recorded_on_success_and_on_failure() {
    let timeout = || fail(ErrorKind::Timeout);
    let a = Fake::new(
        "a",
        [timeout(), timeout(), ok(), timeout(), timeout(), timeout()],
    );
    let b = Fake::new("b", (0..5).map(|_| ok()));
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let mut config = effective();
    config.retry.enabled = false;
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &config, &providers);
    let one = id("one", 0, "m");
    let available = |chain: &Chain| chain.state(&one, Instant::now()) == State::Available;

    // Two failures, a success, two failures: never three in a row.
    for _ in 0..5 {
        chain.transcribe(stt_request(), &FULL).await.unwrap();
        assert!(available(&chain));
    }
    // The third failure in a row starts the cooldown.
    chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert!(!available(&chain));
    assert_eq!(a.calls(), 6);

    // An error that is not the provider's fault is passed on all the same;
    // the tracker ignores it.
    let c = Fake::new("c", [fail_with(error(ErrorKind::InvalidRequest))]);
    let other = routing_fake::providers(&[("three", &[&c])]);
    let chain = stt_chain(vec![ordered(&["three/m"])], &config, &other);
    chain.transcribe(stt_request(), &FULL).await.unwrap_err();
    assert_eq!(
        chain.state(&id("three", 0, "m"), Instant::now()),
        State::Available
    );
}

#[tokio::test(start_paused = true)]
async fn requests_at_the_same_time_are_spread_by_round_robin() {
    fn shared<T: Send + Sync>(_: &T) {}
    let fakes: Vec<_> = ["a", "b", "c"]
        .iter()
        .map(|label| Fake::new(label, (0..4).map(|_| ok_after(50))))
        .collect();
    let providers = providers(&[
        ("one", &[&fakes[0]]),
        ("two", &[&fakes[1]]),
        ("three", &[&fakes[2]]),
    ]);
    let steps = vec![step(
        &["one/m", "two/m", "three/m"],
        Strategy::RoundRobin,
        None,
    )];
    let chain = Arc::new(stt_chain(steps, &effective(), &providers));
    shared(&*chain);
    let start = Instant::now();

    let requests: Vec<_> = (0..12)
        .map(|_| {
            let chain = Arc::clone(&chain);
            tokio::spawn(async move { chain.transcribe(stt_request(), &FULL).await })
        })
        .collect();
    for request in requests {
        let routed = request.await.unwrap().unwrap();
        assert_eq!(routed.attempts.len(), 1);
    }

    for fake in &fakes {
        assert_eq!(
            fake.times(start),
            [Duration::ZERO; 4],
            "four calls, all at once"
        );
    }
    assert_eq!(Instant::now() - start, ms(50));
}
