//! Text in pieces as health and the selectors see it, `max_pieces`, and
//! long text: a target is judged on the whole text, not on each piece.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;
mod routing_speaker;

use routing_fake::{
    FULL, chain_config, effective, fail, id, ms, ok, ok_after, ordered, outcomes, step,
};
use routing_speaker::{Speaker, built, request};
use speakmux_core::config::{ChainKind, ChunkingConfig, LanguageConfig, Strategy};
use speakmux_core::routing::chain::{Chain, Providers};
use speakmux_core::routing::health::State;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

/// Ten sentences of ten characters each.
fn ten() -> String {
    ["Aaaa bbbb."; 10].join(" ")
}

/// A chain over one step of `targets` with `strategy` and a step deadline of
/// `deadline_ms`, then nothing.
fn one_step(
    targets: &[&str],
    strategy: Strategy,
    deadline_ms: Option<u64>,
    providers: &Providers,
) -> Chain {
    let steps = vec![step(targets, strategy, deadline_ms)];
    let config = chain_config(ChainKind::Tts, 60_000, steps);
    Chain::new(
        "speak",
        &config,
        &effective(),
        providers,
        ChunkingConfig::default(),
        LanguageConfig::default(),
    )
    .unwrap()
}

fn cooling(chain: &Chain) -> bool {
    let state = chain.state(&id("a", 0, "v"), Instant::now());
    matches!(state, State::CoolingDown { .. })
}

/// Text that would need more pieces than `max_pieces` is refused for that
/// target before any call, like any limit, and the next target speaks it.
#[tokio::test(start_paused = true)]
async fn text_needing_more_than_max_pieces_is_refused_for_that_target() {
    let limited = Speaker::new([]);
    let other = Speaker::new([ok()]);
    let providers = built(&[("a", &limited), ("b", &other)], 10);
    let config = chain_config(ChainKind::Tts, 60_000, vec![ordered(&["a/v", "b/v"])]);
    let two = ChunkingConfig {
        enabled: true,
        max_pieces: 2,
    };
    let chain = Chain::new(
        "speak",
        &config,
        &effective(),
        &providers,
        two,
        LanguageConfig::default(),
    )
    .unwrap();
    let text = ten();

    let routed = chain.synthesize(request(&text), &FULL).await.unwrap();

    assert!(limited.heard().is_empty());
    assert_eq!(other.heard(), [text]);
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/v".to_owned(), "input_too_large"),
            ("b/v".to_owned(), "ok")
        ]
    );
    assert!(routed.attempts[0].latency.is_zero());
    assert!(!cooling(&chain));
}

/// A target that answers each piece in 300 ms cannot speak ten pieces in a
/// step of one second. Its fourth piece is cut with the time it had for the
/// whole text, so each such request counts as a failure, and after
/// `failure_threshold` of them (3) it is set aside.
#[tokio::test(start_paused = true)]
async fn a_target_too_slow_for_the_whole_text_is_set_aside() {
    let slow = Speaker::new(vec![ok_after(300); 12]);
    let providers = built(&[("a", &slow)], 10);
    let chain = one_step(&["a/v"], Strategy::Ordered, Some(1_000), &providers);

    for request_number in 1..=3 {
        assert!(!cooling(&chain), "before request {request_number}");
        let error = chain.synthesize(request(&ten()), &FULL).await.unwrap_err();
        assert!(matches!(error, ChainError::AllFailed { .. }), "{error:?}");
        assert_eq!(error.code(), "provider_timeout");
        assert_eq!(
            error.attempts().last().unwrap().outcome,
            Err("provider_timeout")
        );
    }

    assert_eq!(slow.heard().len(), 12);
    assert!(cooling(&chain));
}

/// When the step ends just as a piece answers, the next piece is not sent:
/// the target fails as if cut, with the time it had for the whole text, and
/// is set aside after `failure_threshold` such requests.
#[tokio::test(start_paused = true)]
async fn a_target_stopped_between_pieces_is_judged_as_cut() {
    let slow = Speaker::new(vec![ok_after(250); 12]);
    let providers = built(&[("a", &slow)], 10);
    let chain = one_step(&["a/v"], Strategy::Ordered, Some(1_000), &providers);

    for request_number in 1..=3 {
        assert!(!cooling(&chain), "before request {request_number}");
        let error = chain.synthesize(request(&ten()), &FULL).await.unwrap_err();
        let mut expected = vec![("a/v".to_owned(), "ok"); 4];
        expected.push(("a/v".to_owned(), "provider_timeout"));
        assert_eq!(outcomes(error.attempts()), expected);
        assert!(error.attempts()[4].latency.is_zero());
    }

    assert_eq!(slow.heard().len(), 12);
    assert!(cooling(&chain));
}

/// A target that speaks text in pieces is told to health as an answer once,
/// dated to the start of the call that answered its last piece. So a
/// failure cooldown that began while it spoke is ended by a later piece
/// that answered: pieces 2, 4 and 6 each fail once and answer when sent
/// again, and the third failure (`failure_threshold`) starts a cooldown
/// that the answer to piece 6 ends.
#[tokio::test(start_paused = true)]
async fn a_cooldown_that_began_during_the_pieces_is_ended_by_a_later_piece() {
    let transport = || fail(ErrorKind::Transport);
    let script = [
        ok(),
        transport(),
        ok(),
        ok(),
        transport(),
        ok(),
        ok(),
        transport(),
        ok(),
    ];
    let speaker = Speaker::new(script);
    let chain = one_step(
        &["a/v"],
        Strategy::Ordered,
        None,
        &built(&[("a", &speaker)], 10),
    );

    let routed = chain
        .synthesize(request(&["Aaaa bbbb."; 6].join(" ")), &FULL)
        .await
        .unwrap();

    assert_eq!(routed.attempts.len(), 9);
    assert_eq!(speaker.heard().len(), 9);
    assert!(!cooling(&chain));
}

/// The `latency` strategy gets one time per target per request: for text in
/// pieces, the time of all its pieces added up. A target that speaks ten
/// pieces of 300 ms each (3 s in all) is slower than one that speaks the
/// whole text in 500 ms, though each of its calls is shorter.
#[tokio::test(start_paused = true)]
async fn the_latency_strategy_compares_the_time_of_the_whole_text() {
    let pieces = Speaker::new(vec![ok_after(300); 10]);
    let whole = Speaker::new(vec![ok_after(500); 2]);
    let providers = built(&[("a", &pieces), ("b", &whole)], 10);
    let chain = one_step(&["a/v", "b/v"], Strategy::Latency, None, &providers);

    let first = chain.synthesize(request(&ten()), &FULL).await.unwrap();
    let second = chain.synthesize(request(&ten()), &FULL).await.unwrap();
    let third = chain.synthesize(request(&ten()), &FULL).await.unwrap();

    assert_eq!(first.target.to_string(), "a/v");
    assert_eq!(first.attempts.len(), 10);
    assert_eq!(second.target.to_string(), "b/v");
    assert_eq!(third.target.to_string(), "b/v");
    assert_eq!(outcomes(&third.attempts), [("b/v".to_owned(), "ok")]);
    assert_eq!(pieces.heard().len(), 10);
}

/// Two megabytes of text are spoken in pieces, each within the limit and in
/// order, with nothing left out but the spaces at the breaks; the pieces of
/// a request borrow its text, so building them copies none of it.
#[tokio::test(start_paused = true)]
async fn long_text_is_spoken_in_pieces_within_the_limit() {
    let text = vec!["Word word word."; 140_000].join(" ");
    assert!(text.len() > 2_000_000);
    let speaker = Speaker::new(vec![ok(); 32]);
    let providers = built(&[("a", &speaker)], 80_000);
    let chain = one_step(&["a/v"], Strategy::Ordered, None, &providers);

    let routed = chain.synthesize(request(&text), &FULL).await.unwrap();

    let heard = speaker.heard();
    assert!(heard.len() > 1 && heard.len() <= 32, "{}", heard.len());
    assert!(heard.iter().all(|piece| piece.chars().count() <= 80_000));
    assert_eq!(heard.join(" "), text);
    assert_eq!(routed.attempts.len(), heard.len());
    assert!(
        routed
            .attempts
            .iter()
            .all(|attempt| attempt.outcome.is_ok())
    );
}

/// The time of an answer is the time of the calls that answered for the
/// target that answered: one call's for text spoken whole, the pieces'
/// added up for text spoken in pieces, without a failed call or the calls
/// of a target that gave up before.
#[tokio::test(start_paused = true)]
async fn the_time_of_an_answer_in_pieces_is_its_pieces_added_up() {
    let three = "Aaaa bbbb. Cccc dddd. Eeee ffff.";
    let split = Speaker::new([
        ok_after(100),
        fail(ErrorKind::Transport),
        ok_after(200),
        ok_after(300),
    ]);
    let chain = one_step(
        &["a/v"],
        Strategy::Ordered,
        None,
        &built(&[("a", &split)], 10),
    );
    let routed = chain.synthesize(request(three), &FULL).await.unwrap();
    assert_eq!(routed.attempts.len(), 4);
    assert_eq!(routed.latency, ms(600));

    let gives_up = Speaker::new([
        ok_after(100),
        fail(ErrorKind::Transport),
        fail(ErrorKind::Transport),
    ]);
    let whole = Speaker::new([ok_after(50)]);
    let providers = built(&[("a", &gives_up), ("b", &whole)], 10);
    let chain = one_step(&["a/v", "b/v"], Strategy::Ordered, None, &providers);
    let routed = chain.synthesize(request(three), &FULL).await.unwrap();
    assert_eq!(routed.target.to_string(), "b/v");
    assert_eq!(routed.latency, ms(50));
}
