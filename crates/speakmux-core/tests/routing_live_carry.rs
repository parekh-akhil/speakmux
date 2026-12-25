//! A live session that goes on in another session of a provider: after a
//! break, and close to the longest a provider allows. The clock is paused, so
//! every time is exact.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use routing_fake::{chain_config, effective, id, ms, ordered, outcomes};
use speakmux_core::config::{ChainKind, Strategy};
use speakmux_core::routing::chain::{Chain, GatewaySettings, ModelInfo, Provider, Providers};
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::live::{Hearing, Said};
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::speech::{ErrorKind, LiveEvent, LiveRequest, Phrase, Turns, Word};
use speakmux_core::testkit::{Cue, ScriptedLive};
use tokio::time::Instant;

const JITTER: FixedJitter = FixedJitter(1.0);

/// The bytes of one second of audio.
const SECOND: usize = 2_000;

/// A chain over `a` and `b`, or `a` alone.
fn chain(served: &[&Arc<ScriptedLive>]) -> Chain {
    let mut built = Providers::new();
    let names = ["a", "b"];
    for (name, live) in names.into_iter().zip(served) {
        let provider = Provider {
            stt: Some(Arc::clone(live) as _),
            tts: None,
        };
        let model = ModelInfo {
            id: "v".to_owned(),
            kind: ChainKind::Stt,
            limits: Limits::default(),
        };
        built = built
            .with(name, Strategy::Ordered, vec![provider])
            .with_model(name, model);
    }
    let targets = &["a/v", "b/v"][..served.len()];
    let config = chain_config(ChainKind::Stt, 60_000, vec![ordered(targets)]);
    let settings = GatewaySettings::default();
    Chain::new("listen", &config, &effective(), &built, settings.into()).unwrap()
}

async fn open(chain: &Chain, turns: Turns) -> (Hearing, Said<'_>) {
    let request = LiveRequest {
        model: "v".to_owned(),
        language: None,
        prompt: None,
        sample_rate: 1_000,
        turns,
    };
    chain.live(request, &JITTER).await.unwrap().value
}

const PAUSES: Turns = Turns::Detected {
    silence_ms: Some(500),
    optional: true,
};

fn silence(seconds: usize) -> Bytes {
    Bytes::from(vec![0; seconds * SECOND])
}

fn speech(seconds: usize) -> Bytes {
    let one = [3_000_i16.to_le_bytes(), (-3_000_i16).to_le_bytes()].concat();
    Bytes::from(one.repeat(seconds * SECOND / 4))
}

fn partial(text: &str) -> LiveEvent {
    LiveEvent::Partial {
        text: text.to_owned(),
    }
}

fn settled(text: &str) -> LiveEvent {
    LiveEvent::Settled {
        text: text.to_owned(),
    }
}

fn phrase(text: &str, committed: bool) -> LiveEvent {
    LiveEvent::Phrase(Phrase {
        text: text.to_owned(),
        committed,
        ..Phrase::default()
    })
}

/// A phrase of one word, said from `at` for a second.
fn timed(text: &str, at: f64) -> LiveEvent {
    LiveEvent::Phrase(Phrase {
        text: text.to_owned(),
        words: vec![Word {
            word: text.to_owned(),
            start: at,
            end: at + 1.0,
        }],
        ..Phrase::default()
    })
}

async fn heard(said: &mut Said<'_>, count: usize) -> Vec<LiveEvent> {
    let mut events = Vec::new();
    for _ in 0..count {
        events.push(said.next().await.unwrap().unwrap());
    }
    events
}

/// The phrase under way is heard again by the next session, from its start
/// and with its end, and the one before it is not.
#[tokio::test(start_paused = true)]
async fn after_a_break_the_open_phrase_is_sent_again() {
    let live = Arc::new(ScriptedLive::new([
        vec![
            Cue::Commits(1),
            Cue::committed("one"),
            Cue::Heard(2 * SECOND),
            Cue::settled("two"),
            Cue::Commits(2),
            Cue::fail(ErrorKind::Transport),
        ],
        vec![
            Cue::Heard(SECOND),
            Cue::settled("too"),
            Cue::Commits(1),
            Cue::committed("too"),
            Cue::Heard(2 * SECOND),
            Cue::settled("three"),
        ],
    ]));
    let chain = chain(&[&live]);
    let (mut hearing, mut said) = open(&chain, Turns::Committed).await;

    let talk = async {
        hearing.audio(silence(1)).await.unwrap();
        hearing.commit().await.unwrap();
        hearing.audio(speech(1)).await.unwrap();
        hearing.commit().await.unwrap();
        tokio::time::sleep(ms(100)).await;
        hearing.audio(silence(1)).await.unwrap();
        hearing.finish().await.unwrap();
    };
    let ((), events) = tokio::join!(talk, heard(&mut said, 5));

    let expected = [
        phrase("one", true),
        settled("two"),
        partial("too"),
        phrase("too", true),
        settled("three"),
    ];
    assert_eq!(events, expected);
    assert_eq!(said.next().await.unwrap(), None);
    let sent = live.sent();
    assert_eq!(sent[1].audio, [speech(1), silence(1)].concat());
    assert_eq!((sent[1].commits, sent[1].finished), (1, true));
    // What it cost: three seconds, and one of them twice.
    let stays = said.stays();
    assert_eq!(stays.len(), 1);
    assert_eq!(stays[0].heard, Duration::from_secs(4));
    assert_eq!(stays[0].provider_requests, ["session-1", "session-2"]);
    assert_eq!(hearing.heard(), Duration::from_secs(3));
    assert!(said.moved().is_none());
}

/// Without a commit the times of the words say what is over, and the times
/// of the next session count on from there.
#[tokio::test(start_paused = true)]
async fn the_times_go_on_from_one_session_to_the_next() {
    let live = Arc::new(ScriptedLive::new([
        vec![
            Cue::Heard(4 * SECOND),
            Cue::Say(timed("one", 1.0)),
            Cue::fail(ErrorKind::Transport),
        ],
        vec![
            Cue::Heard(2 * SECOND),
            Cue::Say(LiveEvent::SpeechStarted { at: 0.5 }),
            Cue::Say(timed("two", 0.5)),
        ],
    ]));
    let chain = chain(&[&live]);
    let (mut hearing, mut said) = open(&chain, PAUSES).await;
    hearing.audio(speech(4)).await.unwrap();

    let events = heard(&mut said, 3).await;

    let started = LiveEvent::SpeechStarted { at: 2.5 };
    assert_eq!(events, [timed("one", 1.0), started, timed("two", 2.5)]);
    assert_eq!(live.sent()[1].audio.len(), 2 * SECOND);
}

/// The second break in a row passes the target over, and the client's app
/// is told who goes on. A phrase clears the count.
#[tokio::test(start_paused = true)]
async fn a_target_that_breaks_twice_gives_way_to_the_next() {
    let breaks = || vec![Cue::Heard(2), Cue::fail(ErrorKind::Upstream)];
    let first = Arc::new(ScriptedLive::new([breaks(), breaks()]));
    let second = Arc::new(ScriptedLive::new([vec![
        Cue::Heard(2),
        Cue::phrase("hello"),
    ]]));
    let chain = chain(&[&first, &second]);
    let (mut hearing, mut said) = open(&chain, PAUSES).await;
    hearing.audio(speech(1)).await.unwrap();

    assert_eq!(heard(&mut said, 1).await, [phrase("hello", false)]);

    let moved = said.moved().unwrap();
    assert_eq!(moved.target, id("b", 0, "v"));
    assert_eq!(outcomes(&moved.attempts), [("b/v".to_owned(), "ok")]);
    assert!(said.moved().is_none());
    let stays = said.stays();
    assert_eq!((stays[0].broke, stays[1].broke), (true, false));
    assert_eq!(stays[0].heard, Duration::from_secs(2));
    assert_eq!(stays[1].heard, Duration::from_secs(1));
    // Who ends phrases was settled when the client was told.
    let certain = Turns::Detected {
        silence_ms: Some(500),
        optional: false,
    };
    assert_eq!(second.requests()[0].turns, certain);
}

/// What the client says while nobody listens is kept for who comes next.
#[tokio::test(start_paused = true)]
async fn audio_that_comes_between_two_sessions_is_not_lost() {
    let live = Arc::new(ScriptedLive::new([
        vec![Cue::Heard(SECOND), Cue::fail(ErrorKind::Transport)],
        vec![Cue::wait(5_000), Cue::Commits(1), Cue::committed("hello")],
    ]));
    let chain = chain(&[&live]);
    let (mut hearing, mut said) = open(&chain, Turns::Committed).await;
    hearing.audio(speech(1)).await.unwrap();

    let talk = async {
        for _ in 0..30 {
            tokio::time::sleep(ms(100)).await;
            hearing.audio(silence(1)).await.unwrap();
        }
        hearing.commit().await.unwrap();
    };
    let ((), events) = tokio::join!(talk, heard(&mut said, 1));

    assert_eq!(events, [phrase("hello", true)]);
    assert_eq!(live.sent()[1].audio.len(), 31 * SECOND);
}

#[tokio::test(start_paused = true)]
async fn when_nobody_goes_on_the_break_is_the_error() {
    let live = Arc::new(ScriptedLive::new([
        vec![Cue::Heard(2), Cue::fail(ErrorKind::Transport)],
        vec![Cue::fail(ErrorKind::Auth)],
    ]));
    let chain = chain(&[&live]);
    let (mut hearing, mut said) = open(&chain, PAUSES).await;
    hearing.audio(speech(1)).await.unwrap();

    let error = said.next().await.unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Transport);
    assert_eq!(said.next().await.unwrap_err().kind(), ErrorKind::Transport);
    let attempts = outcomes(&said.stays()[0].attempts);
    let expected = [
        ("a/v".to_owned(), "ok"),
        ("a/v".to_owned(), "provider_auth"),
    ];
    assert_eq!(attempts, expected);
    assert!(hearing.audio(speech(1)).await.is_err());
}

/// A session of ten minutes is followed by another in its last minute, at
/// the first moment nobody speaks.
#[tokio::test(start_paused = true)]
async fn a_session_is_followed_by_the_next_while_nobody_speaks() {
    let hello = vec![Cue::Heard(546 * SECOND), Cue::phrase("hello")];
    let live = ScriptedLive::new([hello, vec![]]).lasting(Duration::from_secs(600));
    let live = Arc::new(live);
    let chain = chain(&[&live]);
    let (mut hearing, mut said) = open(&chain, PAUSES).await;
    let began = Instant::now();

    let talk = async {
        for second in 0..560 {
            // Someone speaks until the last minute has begun.
            let audio = if second < 545 { speech(1) } else { silence(1) };
            hearing.audio(audio).await.unwrap();
            tokio::time::sleep(Duration::from_secs(1)).await;
            if live.sent().len() == 2 {
                return began.elapsed().as_secs();
            }
        }
        0
    };
    let took = tokio::select! {
        took = talk => took,
        never = async { heard(&mut said, 2).await } => panic!("{never:?}"),
    };

    assert!((545..=548).contains(&took), "{took}");
    let sent = live.sent();
    assert!(sent[0].finished && sent[0].closed);
    assert!(sent[1].audio.len() <= 3 * SECOND, "only silence was kept");
    assert_eq!(said.stays().len(), 1);
}

/// Who never stops speaking is heard by the next session all the same, a
/// little before the end.
#[tokio::test(start_paused = true)]
async fn a_session_is_followed_in_time_when_nobody_pauses() {
    let live = ScriptedLive::new([vec![Cue::Heard(2), Cue::settled("on and")], vec![]]);
    let live = Arc::new(live.lasting(Duration::from_secs(600)));
    let chain = chain(&[&live]);
    let (mut hearing, mut said) = open(&chain, PAUSES).await;
    let began = Instant::now();

    let talk = async {
        while live.sent().len() < 2 {
            hearing.audio(speech(1)).await.unwrap();
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    };
    let words = async {
        heard(&mut said, 1).await;
        said.next().await
    };
    tokio::select! {
        () = talk => {}
        never = words => panic!("{never:?}"),
    }

    let took = began.elapsed().as_secs();
    assert!((589..=592).contains(&took), "{took}");
    // The most that is kept of a phrase.
    assert!(live.sent()[1].audio.len() >= 30 * SECOND);
    assert!(live.sent()[1].audio.len() <= 32 * SECOND);
}
