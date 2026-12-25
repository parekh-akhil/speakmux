//! Live sessions through a chain: opening one with fallback, its two halves,
//! and what health and the `latency` strategy hear of it. The clock is
//! paused, so every time is exact.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use routing_fake::{chain_config, effective, id, ms, ordered, outcomes, step};
use speakmux_core::config::{ChainKind, StepConfig, Strategy};
use speakmux_core::routing::chain::{Chain, GatewaySettings, ModelInfo, Provider, Providers};
use speakmux_core::routing::health::State;
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::live::{Live, Said};
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::routing::trace::{ChainError, Routed};
use speakmux_core::speech::{ErrorKind, LiveEvent, LiveRequest, Phrase, SttProvider, Turns};
use speakmux_core::testkit::{Cue, ScriptedLive};
use tokio::time::Instant;

/// Providers named `a`, `b` and so on, each with the model `v`, which takes
/// the languages `languages`.
fn providers(served: Vec<Arc<dyn SttProvider>>, languages: &[&str]) -> Providers {
    let mut built = Providers::new();
    for (name, stt) in ["a", "b", "c"].into_iter().zip(served) {
        let provider = Provider {
            stt: Some(stt),
            tts: None,
        };
        let model = ModelInfo {
            id: "v".to_owned(),
            kind: ChainKind::Stt,
            limits: Limits {
                languages: languages.iter().map(|&code| code.to_owned()).collect(),
                ..Limits::default()
            },
        };
        built = built
            .with(name, Strategy::Ordered, vec![provider])
            .with_model(name, model);
    }
    built
}

fn chain(steps: Vec<StepConfig>, providers: &Providers) -> Chain {
    let config = chain_config(ChainKind::Stt, 60_000, steps);
    let settings = GatewaySettings::default();
    Chain::new("listen", &config, &effective(), providers, settings.into()).unwrap()
}

fn request() -> LiveRequest {
    LiveRequest {
        model: "the-model-of-the-request".to_owned(),
        language: Some("en".to_owned()),
        prompt: None,
        sample_rate: 16_000,
        turns: Turns::Committed,
    }
}

const JITTER: FixedJitter = FixedJitter(1.0);

async fn open(chain: &Chain) -> Result<Routed<Live<'_>>, ChainError> {
    chain.live(request(), &JITTER).await
}

/// Every event until the end, and the kind of the error that broke the
/// session, if one did.
async fn rest(said: &mut Said<'_>) -> (Vec<LiveEvent>, Option<ErrorKind>) {
    let mut events = Vec::new();
    loop {
        match said.next().await {
            Ok(Some(event)) => events.push(event),
            Ok(None) => return (events, None),
            Err(error) => return (events, Some(error.kind())),
        }
    }
}

fn cooling(chain: &Chain) -> bool {
    let state = chain.state(&id("a", 0, "v"), Instant::now());
    matches!(state, State::CoolingDown { .. })
}

#[tokio::test(start_paused = true)]
async fn audio_goes_in_while_words_come_out() {
    let live = Arc::new(ScriptedLive::new([vec![
        Cue::wait(200),
        Cue::Heard(4),
        Cue::partial("he"),
        Cue::Heard(8),
        Cue::settled("hello"),
        Cue::Commits(1),
        Cue::committed("hello"),
    ]]));
    let chain = chain(vec![ordered(&["a/v"])], &providers(vec![live.clone()], &[]));

    let routed = open(&chain).await.unwrap();

    assert_eq!(routed.latency, ms(200));
    assert_eq!(outcomes(&routed.attempts), [("a/v".to_owned(), "ok")]);
    assert_eq!(live.requests()[0].model, "v");
    let (mut hearing, mut said) = routed.value;
    hearing.audio(Bytes::from_static(b"aabb")).await.unwrap();
    let partial = LiveEvent::Partial {
        text: "he".to_owned(),
    };
    assert_eq!(said.next().await.unwrap(), Some(partial));
    // A wait for an event that is given up loses nothing.
    let waited = tokio::time::timeout(ms(500), said.next()).await;
    assert!(waited.is_err());
    hearing.keep_open().await.unwrap();
    hearing.audio(Bytes::from_static(b"ccdd")).await.unwrap();
    hearing.commit().await.unwrap();
    hearing.finish().await.unwrap();
    let (events, error) = rest(&mut said).await;
    assert_eq!(error, None);
    let settled = LiveEvent::Settled {
        text: "hello".to_owned(),
    };
    let phrase = LiveEvent::Phrase(Phrase {
        text: "hello".to_owned(),
        committed: true,
        ..Phrase::default()
    });
    assert_eq!(events, [settled, phrase]);
    assert_eq!(said.stays()[0].provider_requests, ["session-1"]);
    assert_eq!(hearing.heard(), Duration::from_micros(250));
    let sent = &live.sent()[0];
    assert_eq!(sent.audio, b"aabbccdd");
    assert_eq!((sent.commits, sent.kept_open), (1, 1));
}

/// A provider without live sessions, one that refuses, one that is too slow
/// to open: the next one gets the speech.
#[tokio::test(start_paused = true)]
async fn until_a_session_is_open_the_chain_falls_back() {
    let whole_only = routing_fake::Fake::new("a", []);
    let failures: [(Arc<dyn SttProvider>, &str); 3] = [
        (whole_only, "unsupported_capability"),
        (
            Arc::new(ScriptedLive::always(vec![Cue::fail(ErrorKind::Upstream)])),
            "provider_error",
        ),
        (
            Arc::new(ScriptedLive::always(vec![Cue::wait(60_000)])),
            "provider_timeout",
        ),
    ];
    for (first, code) in failures {
        let second = Arc::new(ScriptedLive::new([vec![]]));
        let steps = vec![
            step(&["a/v"], Strategy::Ordered, Some(5_000)),
            ordered(&["b/v"]),
        ];
        let chain = chain(steps, &providers(vec![first, second.clone()], &[]));

        let routed = open(&chain).await.unwrap();

        assert_eq!(routed.target, id("b", 0, "v"));
        assert_eq!(routed.attempts[0].outcome, Err(code));
        assert_eq!(second.sent().len(), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn a_language_the_model_does_not_take_is_refused_before_a_call() {
    let live = Arc::new(ScriptedLive::new([]));
    let chain = chain(
        vec![ordered(&["a/v"])],
        &providers(vec![live.clone()], &["hi"]),
    );

    let error = open(&chain).await.unwrap_err();

    assert_eq!(error.code(), "unsupported_language");
    assert!(live.requests().is_empty());
}

/// Three breaks without a phrase end the session, and three failures in a row
/// set a target aside.
#[tokio::test(start_paused = true)]
async fn a_target_that_always_breaks_ends_the_session_and_counts() {
    let live = Arc::new(ScriptedLive::always(vec![
        Cue::settled("he"),
        Cue::fail(ErrorKind::Transport),
    ]));
    let built = providers(vec![live.clone()], &[]);
    let chain = chain(vec![ordered(&["a/v"])], &built);

    let (_hearing, mut said) = open(&chain).await.unwrap().value;
    let (events, error) = rest(&mut said).await;

    let first = LiveEvent::Settled {
        text: "he".to_owned(),
    };
    let again = LiveEvent::Partial {
        text: "he".to_owned(),
    };
    assert_eq!(events, [first, again.clone(), again]);
    assert_eq!(error, Some(ErrorKind::Transport));
    assert_eq!(live.requests().len(), 3);
    assert_eq!(said.stays().len(), 1);
    assert_eq!(said.stays()[0].attempts.len(), 3);
    assert!(cooling(&chain), "three breaks in a row set a target aside");
}

/// Leaving says nothing against the target: it had answered, which clears
/// the failures before it.
#[tokio::test(start_paused = true)]
async fn a_client_that_leaves_is_no_failure_and_ends_the_session() {
    let breaks = || vec![Cue::partial("he"), Cue::fail(ErrorKind::Transport)];
    let live = Arc::new(ScriptedLive::new([
        breaks(),
        breaks(),
        vec![Cue::partial("hello")],
        breaks(),
        breaks(),
        vec![Cue::partial("hello")],
    ]));
    let chain = chain(vec![ordered(&["a/v"])], &providers(vec![live.clone()], &[]));

    for number in 1..=2 {
        let (hearing, mut said) = open(&chain).await.unwrap().value;
        for _ in 0..3 {
            assert!(said.next().await.unwrap().is_some());
        }
        let last = number * 3 - 1;
        assert!(!live.sent()[last].closed);
        drop((hearing, said));
        assert!(live.sent()[last].closed);
        assert!(!cooling(&chain), "after client {number}");
    }
}

#[tokio::test(start_paused = true)]
async fn audio_reaches_the_provider_at_its_own_rate() {
    let live = Arc::new(ScriptedLive::new([vec![]]).at(8_000));
    let chain = chain(vec![ordered(&["a/v"])], &providers(vec![live.clone()], &[]));
    let (mut hearing, mut said) = open(&chain).await.unwrap().value;

    for _ in 0..10 {
        hearing.audio(Bytes::from(vec![0; 3_200])).await.unwrap();
    }
    hearing.finish().await.unwrap();

    assert_eq!(rest(&mut said).await, (Vec::new(), None));
    assert_eq!(hearing.heard(), Duration::from_secs(1));
    assert_eq!(live.sent()[0].audio.len(), 16_000);
}

/// `a` opens faster and transcribes a clip slower; each kind of request goes
/// to the target that is fast for it, so one says nothing of the other.
#[tokio::test(start_paused = true)]
async fn the_fastest_to_open_is_chosen() {
    let slow = Arc::new(ScriptedLive::always(vec![Cue::wait(500)]));
    let fast = Arc::new(ScriptedLive::always(vec![Cue::wait(100)]));
    let built = providers(vec![slow, fast], &[]);
    let steps = vec![step(&["a/v", "b/v"], Strategy::Latency, None)];
    let chain = chain(steps, &built);
    for _ in 0..2 {
        drop(open(&chain).await.unwrap());
    }

    let routed = open(&chain).await.unwrap();

    assert_eq!(routed.target, id("b", 0, "v"));
}

/// Half a second of a loud tone at 16 kHz.
fn speech() -> Bytes {
    let one = [3_000_i16.to_le_bytes(), (-3_000_i16).to_le_bytes()].concat();
    Bytes::from(one.repeat(4_000))
}

/// A provider that stays connected and stops answering breaks the session
/// `idle_timeout_ms` (15 seconds) after the first speech it left unanswered.
#[tokio::test(start_paused = true)]
async fn a_provider_that_stops_answering_speech_breaks_the_session() {
    let silent = || {
        ScriptedLive::new([
            vec![Cue::Heard(16_000), Cue::settled("hello")],
            vec![Cue::fail(ErrorKind::Auth)],
            vec![Cue::fail(ErrorKind::Auth)],
        ])
    };
    for (live, breaks) in [(silent().watched(), true), (silent(), false)] {
        let chain = chain(
            vec![ordered(&["a/v"])],
            &providers(vec![Arc::new(live)], &[]),
        );
        let (mut hearing, mut said) = open(&chain).await.unwrap().value;
        hearing.audio(speech()).await.unwrap();
        assert!(said.next().await.unwrap().is_some());

        let talk = async {
            for _ in 0..60 {
                tokio::time::sleep(ms(500)).await;
                hearing.audio(speech()).await.unwrap();
            }
        };
        let began = Instant::now();
        let outcome = tokio::select! {
            said = said.next() => Some(said.unwrap_err().kind()),
            () = talk => None,
        };

        assert_eq!(outcome, breaks.then_some(ErrorKind::Timeout));
        if breaks {
            let took = began.elapsed();
            assert!(took >= ms(15_500) && took <= ms(16_500), "{took:?}");
        }
    }
}

/// A quiet room is no reason to give a provider up.
#[tokio::test(start_paused = true)]
async fn a_provider_may_say_nothing_while_nobody_speaks() {
    let live = Arc::new(ScriptedLive::always(vec![]).watched());
    let chain = chain(vec![ordered(&["a/v"])], &providers(vec![live], &[]));
    let (mut hearing, mut said) = open(&chain).await.unwrap().value;
    hearing.audio(speech()).await.unwrap();
    hearing.audio(Bytes::from(vec![0; 320_000])).await.unwrap();

    let waited = tokio::time::timeout(Duration::from_secs(120), said.next()).await;

    assert!(waited.is_err());
}

#[tokio::test(start_paused = true)]
async fn a_text_to_speech_chain_cannot_listen() {
    let fake = routing_fake::Fake::new("a", []);
    let built = routing_fake::providers(&[("a", &[&fake])]);
    let config = chain_config(ChainKind::Tts, 60_000, vec![ordered(&["a/v"])]);
    let settings = GatewaySettings::default();
    let chain = Chain::new("speak", &config, &effective(), &built, settings.into()).unwrap();

    let error = open(&chain).await.unwrap_err();

    assert_eq!(error.code(), "chain_kind_mismatch");
}
