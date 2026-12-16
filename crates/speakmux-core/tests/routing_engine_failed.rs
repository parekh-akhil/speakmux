//! A request whose calls all failed for the same reason ends with that
//! reason: when every failed call has the same code, other than
//! `invalid_request`, the chain ends with `ChainError::AllFailed` and the
//! code; any other mix ends `chain_exhausted`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use routing_fake::{
    FULL, Fake, RAW, effective, error, fail, fail_after, fail_with, ms, ordered, outcomes,
    providers, stt_chain, stt_request,
};
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

/// Two targets, the first failing with `first` and the second with
/// `second`, on every call the retry policy makes.
async fn ended_by(first: ErrorKind, second: ErrorKind) -> ChainError {
    let a = Fake::new("a", [fail(first), fail(first)]);
    let b = Fake::new("b", [fail(second), fail(second)]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);
    chain.transcribe(stt_request(), &FULL).await.unwrap_err()
}

#[tokio::test(start_paused = true)]
async fn every_call_failing_with_one_provider_code_ends_with_that_code() {
    let cases = [
        (ErrorKind::Quota, ErrorKind::Quota, "provider_quota"),
        (ErrorKind::Auth, ErrorKind::Auth, "provider_auth"),
        (ErrorKind::Timeout, ErrorKind::Timeout, "provider_timeout"),
        (ErrorKind::Transport, ErrorKind::Transport, "provider_error"),
        (
            ErrorKind::Transport,
            ErrorKind::InvalidResponse,
            "provider_error",
        ),
    ];
    for (first, second, code) in cases {
        let ended = ended_by(first, second).await;

        let ChainError::AllFailed { error, attempts } = &ended else {
            panic!("{first:?} {second:?}: {ended:?}");
        };
        assert_eq!(ended.code(), code);
        assert_eq!(error.code(), code);
        assert_eq!(error.kind(), second, "the last failed call's error");
        assert!(!attempts.is_empty());
        assert!(
            attempts.iter().all(|attempt| attempt.outcome == Err(code)),
            "{attempts:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn calls_that_failed_for_different_reasons_exhaust_the_chain() {
    let ended = ended_by(ErrorKind::Quota, ErrorKind::Auth).await;

    assert!(matches!(ended, ChainError::Exhausted { .. }), "{ended:?}");
    assert_eq!(ended.code(), "chain_exhausted");
}

/// Every target saying the request is beyond it ends with that code too,
/// as a refusal by the limits of every target does.
#[tokio::test(start_paused = true)]
async fn calls_that_all_failed_with_a_code_about_the_request_end_with_it() {
    for (kind, code) in [
        (ErrorKind::InputTooLarge, "input_too_large"),
        (ErrorKind::UnsupportedFormat, "unsupported_format"),
        (ErrorKind::UnsupportedLanguage, "unsupported_language"),
        (ErrorKind::UnsupportedCapability, "unsupported_capability"),
    ] {
        let ended = ended_by(kind, kind).await;

        assert!(matches!(ended, ChainError::AllFailed { .. }), "{ended:?}");
        assert_eq!(ended.code(), code);
    }
}

/// A provider's `invalid_request` lets the chain move on only when the
/// target does not know its model; every target saying so means the
/// targets ran out, not that the request was wrong.
#[tokio::test(start_paused = true)]
async fn targets_that_do_not_know_their_model_exhaust_the_chain() {
    let unknown = || fail_with(error(ErrorKind::InvalidRequest).with_status(404));
    let a = Fake::new("a", [unknown()]);
    let b = Fake::new("b", [unknown()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);

    let ended = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert!(matches!(ended, ChainError::Exhausted { .. }), "{ended:?}");
}

/// The deadline comes first: a chain whose time ran out ends
/// `provider_timeout` with the deadline, whatever its calls failed with.
#[tokio::test(start_paused = true)]
async fn the_deadline_of_the_chain_still_ends_it_first() {
    let a = Fake::new("a", [fail_after(60_000, ErrorKind::Quota)]);
    let providers = providers(&[("one", &[&a])]);
    let chain = stt_chain(vec![ordered(&["one/m"])], &effective(), &providers);

    let ended = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert!(matches!(ended, ChainError::Deadline { .. }), "{ended:?}");
}

/// The message names the shared code and the attempts, never what a
/// provider said; the error has no source that would.
#[tokio::test(start_paused = true)]
async fn the_message_names_the_code_and_the_attempts_and_nothing_a_provider_said() {
    let quota = || fail_with(error(ErrorKind::Quota).with_status(429));
    let a = Fake::new("a", [quota()]);
    let b = Fake::new("b", [quota()]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let chain = stt_chain(vec![ordered(&["one/m", "two/m"])], &effective(), &providers);

    let ended = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert_eq!(
        ended.to_string(),
        "every call failed with provider_quota: one/m: provider_quota, two/m: provider_quota"
    );
    assert!(!format!("{ended:?}").contains(RAW));
    assert!(!format!("{ended}").contains(RAW));
    assert!(std::error::Error::source(&ended).is_none());
    assert_eq!(
        outcomes(ended.attempts()),
        [
            ("one/m".to_owned(), "provider_quota"),
            ("two/m".to_owned(), "provider_quota")
        ]
    );
}

/// An attempt keeps its provider's error for a log that asks for it: its
/// status and its message are there through their own methods, and its
/// `Debug` shows neither the message nor anything else a provider said.
#[tokio::test(start_paused = true)]
async fn an_attempt_keeps_the_providers_message_only_for_who_asks() {
    let failing = || fail_with(error(ErrorKind::Upstream).with_status(500));
    let a = Fake::new("a", [failing(), failing()]);
    let providers = providers(&[("one", &[&a])]);
    let chain = stt_chain(vec![ordered(&["one/m"])], &effective(), &providers);

    let ended = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    let attempt = &ended.attempts()[0];
    assert_eq!(attempt.status(), Some(500));
    assert_eq!(attempt.provider_message(), Some(RAW));
    assert_eq!(attempt.refusal(), None);
    assert!(!format!("{attempt:?}").contains(RAW), "{attempt:?}");
    assert!(format!("{attempt:?}").contains("500"), "{attempt:?}");
}

/// A cut carries the gateway's own text and no status, and is no refusal:
/// the call was made.
#[tokio::test(start_paused = true)]
async fn a_cut_call_has_no_status() {
    let a = Fake::new("a", [fail_after(61_000, ErrorKind::Quota)]);
    let providers = providers(&[("one", &[&a])]);
    let chain = stt_chain(vec![ordered(&["one/m"])], &effective(), &providers);

    let ended = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    let attempt = &ended.attempts()[0];
    assert_eq!(attempt.outcome, Err("provider_timeout"));
    assert_eq!(attempt.status(), None);
    assert_ne!(attempt.provider_message(), Some(RAW));
    assert_eq!(attempt.refusal(), None);
}

/// The chain says when the soonest quota cooldown among its targets ends,
/// so that an answer can tell the caller when to come back; a cooldown of
/// another cause does not count.
#[tokio::test(start_paused = true)]
async fn the_soonest_end_of_a_quota_cooldown_is_known() {
    let quota_in =
        |seconds: u64| fail_with(error(ErrorKind::Quota).with_retry_after(ms(seconds * 1000)));
    let a = Fake::new("a", [quota_in(7), quota_in(7)]);
    let b = Fake::new("b", [quota_in(20), quota_in(20)]);
    let c = Fake::new("c", [fail(ErrorKind::Auth)]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b]), ("three", &[&c])]);
    let chain = stt_chain(
        vec![ordered(&["three/m", "two/m", "one/m"])],
        &effective(),
        &providers,
    );
    let start = Instant::now();
    assert_eq!(chain.quota_cooldown_end(start), None);

    chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    let now = Instant::now();
    assert_eq!(chain.quota_cooldown_end(now), Some(now + ms(7_000)));
    assert_eq!(
        chain.quota_cooldown_end(now + ms(7_000)),
        Some(now + ms(20_000))
    );
    assert_eq!(chain.quota_cooldown_end(now + ms(20_000)), None);
}
