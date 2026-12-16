//! A refusal by the limits belongs to the written target: it is made once,
//! before the target's keys are ordered, it reaches neither health nor the
//! selectors, and a request that only refusals ended has the refusal's code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use bytes::Bytes;
use routing_fake::{
    FULL, Fake, both, effective, fail, id, ok, ok_after, ordered, outcomes, providers, step,
    stt_chain, stt_request,
};
use speakmux_core::config::{ChainKind, Strategy};
use speakmux_core::routing::chain::{ModelInfo, Providers};
use speakmux_core::routing::health::State;
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{AudioFormat, AudioInput, ErrorKind, SttRequest};
use tokio::time::Instant;

fn limited(entry: &str, limits: Limits, built: Providers) -> Providers {
    built.with_model(
        entry,
        ModelInfo {
            id: "m".to_owned(),
            kind: ChainKind::Stt,
            limits,
        },
    )
}

fn at_most_bytes(max: u64) -> Limits {
    Limits {
        max_bytes: Some(max),
        ..Limits::default()
    }
}

/// Five bytes of MP3, one more than `at_most_bytes(4)` takes.
fn large() -> SttRequest {
    SttRequest {
        audio: AudioInput {
            bytes: Bytes::from_static(b"zq-xx"),
            format: AudioFormat::Mp3,
        },
        ..stt_request()
    }
}

/// A written target that is refused is never reached: its round robin among
/// the keys stays where it was, so the next request that it takes starts
/// at its first key.
#[tokio::test(start_paused = true)]
async fn a_refused_written_target_does_not_move_its_round_robin() {
    let (one, two) = (Fake::new("one", [ok()]), Fake::new("two", [ok()]));
    let other = Fake::new("other", [ok()]);
    let built = providers(&[("b", &[&other])]).with(
        "a",
        Strategy::RoundRobin,
        vec![both(&one), both(&two)],
    );
    let built = limited("a", at_most_bytes(4), built);
    let chain = stt_chain(vec![ordered(&["a/m", "b/m"])], &effective(), &built);

    let routed = chain.transcribe(large(), &FULL).await.unwrap();
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/m".to_owned(), "input_too_large"),
            ("b/m".to_owned(), "ok")
        ]
    );

    let first = chain.transcribe(stt_request(), &FULL).await.unwrap();
    let second = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(first.target.to_string(), "a/m");
    assert_eq!(second.target.to_string(), "a/m#2");
    assert_eq!((one.calls(), two.calls()), (1, 1));
}

/// Refusals of different kinds: the request ends with the code of the
/// first.
#[tokio::test(start_paused = true)]
async fn refusals_that_differ_end_with_the_first() {
    let (a, b) = (Fake::new("a", []), Fake::new("b", []));
    let only_mp3 = Limits {
        input_formats: vec!["mp3".to_owned()],
        ..Limits::default()
    };
    let built = providers(&[("a", &[&a]), ("b", &[&b])]);
    let built = limited("b", only_mp3, limited("a", at_most_bytes(1), built));

    for (targets, code) in [
        (["a/m", "b/m"], "input_too_large"),
        (["b/m", "a/m"], "unsupported_format"),
    ] {
        let chain = stt_chain(vec![ordered(&targets)], &effective(), &built);
        let error = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
        assert!(matches!(error, ChainError::Refused { .. }), "{error:?}");
        assert_eq!(error.code(), code);
        assert_eq!(error.attempts().len(), 2);
    }
    assert_eq!((a.calls(), b.calls()), (0, 0));
}

/// Once a call was made, the request is no longer one that only refusals
/// ended. A refusal is no call, so it does not count against the failed
/// calls sharing one code: the request ends with the code of the call.
#[tokio::test(start_paused = true)]
async fn a_refusal_and_a_failed_call_end_with_the_calls_code() {
    let (a, b) = (Fake::new("a", []), Fake::new("b", [fail(ErrorKind::Auth)]));
    let built = limited(
        "a",
        at_most_bytes(1),
        providers(&[("a", &[&a]), ("b", &[&b])]),
    );
    let chain = stt_chain(vec![ordered(&["a/m", "b/m"])], &effective(), &built);

    let error = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert!(matches!(error, ChainError::AllFailed { .. }), "{error:?}");
    assert_eq!(error.code(), "provider_auth");
    assert_eq!(
        outcomes(error.attempts()),
        [
            ("a/m".to_owned(), "input_too_large"),
            ("b/m".to_owned(), "provider_auth")
        ]
    );
}

/// While the key of every target that takes the request is set aside as
/// rejected, the request ends as the one that found the key rejected did:
/// a refusal beside it changes the code no more than it does beside a call.
#[tokio::test(start_paused = true)]
async fn a_refusal_beside_a_rejected_key_ends_with_provider_auth() {
    let (a, b) = (Fake::new("a", []), Fake::new("b", [fail(ErrorKind::Auth)]));
    let built = limited(
        "a",
        at_most_bytes(1),
        providers(&[("a", &[&a]), ("b", &[&b])]),
    );
    let chain = stt_chain(vec![ordered(&["a/m", "b/m"])], &effective(), &built);
    let first = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    let second = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    assert_eq!(first.code(), "provider_auth");
    assert_eq!(second.code(), "provider_auth");
    assert_eq!(
        outcomes(second.attempts()),
        [("a/m".to_owned(), "input_too_large")]
    );
    assert!(
        second.to_string().starts_with("no target of the chain"),
        "{second}"
    );
    assert_eq!(b.calls(), 1);
}

/// Under the `latency` strategy a refused target keeps its place: the
/// refusal is no failure for the selector, so the faster target stays
/// first, and health does not set it aside.
#[tokio::test(start_paused = true)]
async fn under_latency_a_refused_target_keeps_its_place() {
    let fast = Fake::new("fast", [ok_after(100), ok_after(100)]);
    let slow = Fake::new("slow", [ok_after(300), ok_after(300)]);
    let built = limited(
        "a",
        at_most_bytes(4),
        providers(&[("a", &[&fast]), ("b", &[&slow])]),
    );
    let steps = vec![step(&["a/m", "b/m"], Strategy::Latency, None)];
    let chain = stt_chain(steps, &effective(), &built);

    // Each target is measured once: `a` at 100 ms, `b` at 300 ms.
    let first = chain.transcribe(stt_request(), &FULL).await.unwrap();
    let second = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(first.target.to_string(), "a/m");
    assert_eq!(second.target.to_string(), "b/m");

    let refused = chain.transcribe(large(), &FULL).await.unwrap();
    assert_eq!(
        outcomes(&refused.attempts),
        [
            ("a/m".to_owned(), "input_too_large"),
            ("b/m".to_owned(), "ok")
        ]
    );
    assert_eq!(
        chain.state(&id("a", 0, "m"), Instant::now()),
        State::Available
    );

    let after = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(outcomes(&after.attempts), [("a/m".to_owned(), "ok")]);
    assert_eq!((fast.calls(), slow.calls()), (2, 2));
}
