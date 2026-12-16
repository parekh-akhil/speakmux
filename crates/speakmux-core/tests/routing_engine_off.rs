//! The chain engine with a part switched off: retry, fallback and health,
//! each alone, and all three together. A part that is off has no effect.
//! Time is paused in every test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use routing_fake::{
    FULL, Fake, all_off, effective, error, fail, fail_after, fail_with, id, ms, ok, ok_after,
    ordered, outcomes, providers, stt_chain, stt_request,
};
use speakmux_core::config::Effective;
use speakmux_core::routing::health::State;
use speakmux_core::routing::time::Jitter;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

/// A jitter that fails the test when it is asked.
struct NeverAsked;

impl Jitter for NeverAsked {
    fn fraction(&self) -> f64 {
        panic!("nothing has a random part here");
    }
}

fn without_retry() -> Effective {
    let mut config = effective();
    config.retry.enabled = false;
    config
}

fn without_fallback() -> Effective {
    let mut config = effective();
    config.fallback.enabled = false;
    config
}

fn without_health() -> Effective {
    let mut config = effective();
    config.health.enabled = false;
    config
}

/// `[retry]` off: a failed target is never called again for the same
/// request, and nothing waits. Fallback still moves on.
#[tokio::test(start_paused = true)]
async fn with_retry_off_a_failed_target_is_not_called_again() {
    let asked_to_wait = error(ErrorKind::Quota).with_retry_after(ms(10));
    let a = Fake::new("a", [fail_after(30, ErrorKind::Timeout)]);
    let b = Fake::new("b", [fail_with(asked_to_wait)]);
    let c = Fake::new("c", [ok()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b]), ("three", &[&c])]);
    let steps = vec![ordered(&["one/m", "two/m", "three/m"])];
    let chain = stt_chain(steps, &without_retry(), &providers);
    let start = Instant::now();

    let routed = chain.transcribe(stt_request(), &NeverAsked).await.unwrap();

    assert_eq!(routed.value.text, "c");
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("one/m".to_owned(), "provider_timeout"),
            ("two/m".to_owned(), "provider_quota"),
            ("three/m".to_owned(), "ok")
        ]
    );
    assert_eq!((a.calls(), b.calls()), (1, 1));
    assert_eq!(c.times(start), [ms(30)], "no wait anywhere");
}

/// `[fallback]` off: the first failure is returned. Retry is a different
/// part and still calls the same target again first.
#[tokio::test(start_paused = true)]
async fn with_fallback_off_the_first_failure_is_returned() {
    let a = Fake::new("a", [fail(ErrorKind::Auth)]);
    let b = Fake::new("b", []);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let steps = || vec![ordered(&["one/m", "two/m"]), ordered(&["two/n"])];
    let chain = stt_chain(steps(), &without_fallback(), &providers);

    let stopped = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert_eq!(stopped.code(), "provider_auth");
    let ChainError::Stopped { error, attempts } = &stopped else {
        panic!("{stopped:?}");
    };
    assert_eq!(error.kind(), ErrorKind::Auth);
    assert_eq!(outcomes(attempts), [("one/m".to_owned(), "provider_auth")]);
    assert_eq!(b.calls(), 0);

    // A failure that may not happen twice is retried on the same target, and
    // the answer of the retry is the chain's answer.
    let retried = Fake::new("retried", [fail(ErrorKind::Transport), ok()]);
    let failing = Fake::new(
        "failing",
        [fail(ErrorKind::Transport), fail(ErrorKind::Timeout)],
    );
    for (fake, expected) in [(&retried, None), (&failing, Some("provider_timeout"))] {
        let providers = routing_fake::providers(&[("one", &[fake]), ("two", &[&b])]);
        let chain = stt_chain(steps(), &without_fallback(), &providers);
        let result = chain.transcribe(stt_request(), &FULL).await;
        assert_eq!(result.as_ref().err().map(ChainError::code), expected);
        assert_eq!(fake.calls(), 2);
        assert_eq!(b.calls(), 0);
    }
}

/// `[health]` off: no target is ever skipped and nothing is remembered.
#[tokio::test(start_paused = true)]
async fn with_health_off_no_target_is_skipped_and_nothing_is_kept() {
    let a = Fake::new("a", (0..5).map(|_| fail(ErrorKind::Auth)));
    let b = Fake::new("b", (0..5).map(|_| fail(ErrorKind::Quota)));
    let c = Fake::new("c", (0..5).map(|_| ok()));
    let providers = providers(&[("one", &[&a]), ("two", &[&b]), ("three", &[&c])]);
    let steps = vec![ordered(&["one/m", "two/m"]), ordered(&["three/m"])];
    let chain = stt_chain(steps, &without_health(), &providers);

    for _ in 0..5 {
        let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();
        assert_eq!(
            routed.attempts.len(),
            3,
            "every target in order, every time"
        );
        for provider in ["one", "two", "three"] {
            assert_eq!(
                chain.state(&id(provider, 0, "m"), Instant::now()),
                State::Available
            );
        }
    }
    assert_eq!((a.calls(), b.calls(), c.calls()), (5, 5, 5));
}

/// With health off there is no "every target is cooling down" either: a
/// chain whose targets all fail ends with their code and its attempts,
/// every time.
#[tokio::test(start_paused = true)]
async fn with_health_off_rejected_keys_are_called_on_every_request() {
    let a = Fake::new("a", (0..3).map(|_| fail(ErrorKind::Auth)));
    let providers = providers(&[("one", &[&a])]);
    let chain = stt_chain(vec![ordered(&["one/m"])], &without_health(), &providers);

    for _ in 0..3 {
        let failed = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
        let ChainError::AllFailed { attempts, .. } = &failed else {
            panic!("{failed:?}");
        };
        assert_eq!(failed.code(), "provider_auth");
        assert_eq!(attempts.len(), 1);
    }
}

/// With retry, fallback and health off and the strategy `ordered`, a chain
/// makes exactly one call to its first target and returns that result.
#[tokio::test(start_paused = true)]
async fn with_every_part_off_the_first_target_is_called_once_and_its_answer_returned() {
    let asked_to_wait = error(ErrorKind::Quota).with_retry_after(ms(10));
    let answers = [
        ok_after(20),
        fail(ErrorKind::Timeout),
        fail(ErrorKind::Transport),
        fail_with(error(ErrorKind::Upstream).with_status(503)),
        fail_with(asked_to_wait),
        fail(ErrorKind::Auth),
        fail(ErrorKind::InputTooLarge),
        fail(ErrorKind::InvalidRequest),
        ok(),
    ];
    let expected = [
        None,
        Some("provider_timeout"),
        Some("provider_error"),
        Some("provider_error"),
        Some("provider_quota"),
        Some("provider_auth"),
        Some("input_too_large"),
        Some("invalid_request"),
        None,
    ];
    let first = Fake::new("first", answers);
    let second = Fake::new("second", []);
    let third = Fake::new("third", []);
    let providers = providers(&[("one", &[&first, &second]), ("two", &[&third])]);
    let steps = vec![ordered(&["one/m", "two/m"]), ordered(&["two/n"])];
    let chain = stt_chain(steps, &all_off(), &providers);
    let start = Instant::now();

    for (request, expected) in expected.into_iter().enumerate() {
        let result = chain.transcribe(stt_request(), &NeverAsked).await;

        assert_eq!(
            first.calls(),
            request + 1,
            "exactly one call for each request"
        );
        match (&result, expected) {
            (Ok(routed), None) => {
                assert_eq!(routed.value.text, "first");
                assert_eq!(outcomes(&routed.attempts), [("one/m".to_owned(), "ok")]);
            }
            (Err(ChainError::Stopped { error, attempts }), Some(code)) => {
                assert_eq!(error.code(), code);
                assert_eq!(outcomes(attempts), [("one/m".to_owned(), code)]);
            }
            other => panic!("request {request}: {other:?}"),
        }
    }
    assert_eq!((second.calls(), third.calls()), (0, 0));
    assert_eq!(Instant::now() - start, ms(20), "only the time of the calls");
}

/// The same with a deadline: the one call is cut and its timeout returned.
#[tokio::test(start_paused = true)]
async fn with_every_part_off_a_call_cut_by_the_deadline_is_the_answer() {
    let slow = Fake::new("slow", [ok_after(90_000)]);
    let other = Fake::new("other", []);
    let providers = providers(&[("one", &[&slow]), ("two", &[&other])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &all_off(), &providers);
    let start = Instant::now();

    let stopped = chain
        .transcribe(stt_request(), &NeverAsked)
        .await
        .unwrap_err();

    assert_eq!(stopped.code(), "provider_timeout");
    let ChainError::Stopped { error, attempts } = &stopped else {
        panic!("{stopped:?}");
    };
    assert_eq!(error.kind(), ErrorKind::Timeout);
    assert_eq!(attempts.len(), 1);
    assert_eq!(Instant::now() - start, ms(60_000));
    assert_eq!(other.calls(), 0);
}
