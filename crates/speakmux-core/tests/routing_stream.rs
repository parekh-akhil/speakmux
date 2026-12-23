//! Speech sent on while it is made: the commit point, and what happens after
//! it. The clock is paused, so every time is exact.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;
mod routing_speaker;

use std::sync::Arc;
use std::time::Duration;

use routing_fake::{FULL, chain_config, effective, id, ms, ordered, outcomes, step};
use routing_speaker::{Speaker, request, samples, wav};
use speakmux_core::config::{ChainKind, StepConfig, Strategy, StreamingConfig};
use speakmux_core::routing::chain::{Chain, GatewaySettings, ModelInfo, Provider, Providers};
use speakmux_core::routing::health::State;
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::stream::StreamedSpeech;
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::routing::trace::{ChainError, Routed};
use speakmux_core::speech::{
    AudioFormat, ErrorKind, Tokens, TtsProvider, TtsRequest,
};
use speakmux_core::testkit::{Beat, ScriptedSpeech};
use tokio::time::Instant;

const PCM: AudioFormat = AudioFormat::Pcm16 {
    sample_rate: 8_000,
};

/// Providers named `a`, `b` and so on, each with the model `v`, which takes
/// `max_chars`.
fn providers(served: Vec<Arc<dyn TtsProvider>>, max_chars: Option<u32>) -> Providers {
    let mut built = Providers::new();
    for (name, tts) in ["a", "b", "c"].into_iter().zip(served) {
        let provider = Provider {
            stt: None,
            tts: Some(tts),
        };
        let model = ModelInfo {
            id: "v".to_owned(),
            kind: ChainKind::Tts,
            limits: Limits {
                max_chars,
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
    let settings = GatewaySettings {
        streaming: StreamingConfig {
            idle_timeout_ms: 1_000,
            ..StreamingConfig::default()
        },
        ..GatewaySettings::default()
    };
    let config = chain_config(ChainKind::Tts, 60_000, steps);
    Chain::new("speak", &config, &effective(), providers, settings.into()).unwrap()
}

fn pcm(text: &str) -> TtsRequest {
    TtsRequest {
        format: PCM,
        ..request(text)
    }
}

async fn open(chain: &Chain, request: TtsRequest) -> Result<Routed<StreamedSpeech>, ChainError> {
    chain.stream(request, Arc::new(FixedJitter(1.0))).await
}

/// All the audio of `speech`, and the kind of the error that broke it, if one did.
async fn rest(speech: &mut StreamedSpeech) -> (Vec<u8>, Option<ErrorKind>) {
    let mut audio = Vec::new();
    loop {
        match speech.next().await {
            Ok(Some(piece)) => audio.extend_from_slice(&piece),
            Ok(None) => return (audio, None),
            Err(error) => return (audio, Some(error.kind())),
        }
    }
}

fn cooling(chain: &Chain) -> bool {
    let state = chain.state(&id("a", 0, "v"), Instant::now());
    matches!(state, State::CoolingDown { .. })
}

#[tokio::test(start_paused = true)]
async fn the_first_sound_comes_before_the_last() {
    let speaker = Arc::new(ScriptedSpeech::new([vec![
        Beat::wait(200),
        Beat::audio(b""),
        Beat::audio(b"aa"),
        Beat::wait(900),
        Beat::audio(b"bbcc"),
    ]]));
    let chain = chain(vec![ordered(&["a/v"])], &providers(vec![speaker], None));
    let began = Instant::now();

    let mut routed = open(&chain, pcm("Hello.")).await.unwrap();

    assert_eq!(began.elapsed(), ms(200));
    assert_eq!(routed.latency, ms(200));
    assert_eq!(outcomes(&routed.attempts), [("a/v".to_owned(), "ok")]);
    let speech = &mut routed.value;
    assert!(speech.as_made());
    assert_eq!(speech.next().await.unwrap().unwrap(), "aa");
    assert_eq!(began.elapsed(), ms(200));
    assert_eq!(speech.next().await.unwrap().unwrap(), "bbcc");
    assert_eq!(began.elapsed(), ms(1_100));
    assert_eq!(speech.next().await.unwrap(), None);
    assert_eq!(speech.next().await.unwrap(), None);
    assert_eq!(speech.seconds(), Some(3.0 / 8_000.0));
    assert_eq!(speech.provider_requests(), ["call-1"]);
    assert!(speech.later_attempts().is_empty());
}

/// An error, a silence longer than the step and an answer without a sound
/// all come before the commit point, so the chain moves on.
#[tokio::test(start_paused = true)]
async fn before_the_first_sound_the_chain_falls_back() {
    let failures = [
        (vec![Beat::fail(ErrorKind::Upstream)], "provider_error"),
        (
            vec![Beat::audio(b""), Beat::fail(ErrorKind::Transport)],
            "provider_error",
        ),
        (
            vec![Beat::audio(b""), Beat::wait(60_000)],
            "provider_timeout",
        ),
        (vec![Beat::audio(b"a")], "provider_error"),
    ];
    for (beats, code) in failures {
        let first = Arc::new(ScriptedSpeech::always(beats));
        let second = Arc::new(ScriptedSpeech::new([vec![Beat::audio(b"zz")]]));
        let steps = vec![
            step(&["a/v"], Strategy::Ordered, Some(5_000)),
            ordered(&["b/v"]),
        ];
        let built = providers(vec![first.clone(), second], None);
        let chain = chain(steps, &built);

        let mut routed = open(&chain, pcm("Hello.")).await.unwrap();

        assert_eq!(routed.target, id("b", 0, "v"));
        assert_eq!(routed.attempts[0].outcome, Err(code));
        assert_eq!(rest(&mut routed.value).await, (b"zz".to_vec(), None));
        assert_eq!(first.open(), 0, "a failed call is ended");
    }
}

#[tokio::test(start_paused = true)]
async fn after_the_first_sound_a_failure_breaks_the_speech_and_counts() {
    let breaks = vec![Beat::audio(b"aa"), Beat::fail(ErrorKind::Transport)];
    let first = Arc::new(ScriptedSpeech::always(breaks));
    let second = Arc::new(ScriptedSpeech::new([]));
    let built = providers(vec![first, second.clone()], None);
    let chain = chain(vec![ordered(&["a/v", "b/v"])], &built);

    for request_number in 1..=3 {
        assert!(!cooling(&chain), "before request {request_number}");
        let mut routed = open(&chain, pcm("Hello.")).await.unwrap();
        let (audio, error) = rest(&mut routed.value).await;
        assert_eq!(audio, b"aa");
        assert_eq!(error.unwrap(), ErrorKind::Transport);
        assert_eq!(routed.value.next().await.unwrap(), None);
        assert_eq!(
            outcomes(routed.value.later_attempts()),
            [("a/v".to_owned(), "provider_error")]
        );
    }

    assert!(cooling(&chain), "three breaks in a row set a target aside");
    assert!(second.heard().is_empty());
}

#[tokio::test(start_paused = true)]
async fn speech_that_falls_silent_is_broken_off() {
    let speaker = Arc::new(ScriptedSpeech::new([vec![
        Beat::audio(b"aa"),
        Beat::wait(999),
        Beat::audio(b"bb"),
        Beat::wait(1_001),
        Beat::audio(b"cc"),
    ]]));
    let built = providers(vec![speaker.clone()], None);
    let chain = chain(vec![ordered(&["a/v"])], &built);

    let mut routed = open(&chain, pcm("Hello.")).await.unwrap();
    let began = Instant::now();
    let (audio, error) = rest(&mut routed.value).await;

    assert_eq!(audio, b"aabb");
    assert_eq!(error.unwrap(), ErrorKind::Timeout);
    assert_eq!(began.elapsed(), ms(1_999));
    drop(routed);
    assert_eq!(speaker.open(), 0);
}

/// The time a reader takes between two pieces is not the provider's.
#[tokio::test(start_paused = true)]
async fn a_slow_reader_does_not_break_the_speech() {
    let speaker = Arc::new(ScriptedSpeech::new([vec![
        Beat::audio(b"aa"),
        Beat::wait(500),
        Beat::audio(b"bb"),
    ]]));
    let chain = chain(vec![ordered(&["a/v"])], &providers(vec![speaker], None));
    let mut routed = open(&chain, pcm("Hello.")).await.unwrap();

    tokio::time::sleep(Duration::from_secs(60)).await;

    assert_eq!(rest(&mut routed.value).await, (b"aabb".to_vec(), None));
}

/// Two sentences for a target that takes ten characters: each goes out as
/// soon as it is there, under one header, also from a provider that cannot
/// stream.
#[tokio::test(start_paused = true)]
async fn a_long_text_goes_out_piece_by_piece() {
    let speaker = Speaker::new([routing_fake::ok_after(300), routing_fake::ok_after(400)]);
    let built = providers(vec![speaker.clone()], Some(10));
    let chain = chain(vec![ordered(&["a/v"])], &built);
    let began = Instant::now();

    let mut routed = open(&chain, request("Aaaa bbbb. Cccc dddd."))
        .await
        .unwrap();

    assert_eq!(began.elapsed(), ms(300));
    let speech = &mut routed.value;
    assert!(!speech.as_made());
    assert_eq!(speaker.heard(), ["Aaaa bbbb."]);
    let first = speech.next().await.unwrap().unwrap();
    assert_eq!(first[44..], samples("Aaaa bbbb."));
    assert_eq!(speech.next().await.unwrap().unwrap(), samples("Cccc dddd."));
    assert_eq!(began.elapsed(), ms(700));
    assert_eq!(speech.next().await.unwrap(), None);
    assert_eq!(
        outcomes(speech.later_attempts()),
        [("a/v".to_owned(), "ok")]
    );
    assert_eq!(speech.later_attempts()[0].latency, ms(400));
}

#[tokio::test(start_paused = true)]
async fn a_later_piece_that_fails_before_its_sound_is_retried() {
    let speaker = Arc::new(ScriptedSpeech::new([
        vec![Beat::audio(b"aa")],
        vec![Beat::fail(ErrorKind::Transport)],
        vec![Beat::audio(b"bb")],
    ]));
    let built = providers(vec![speaker.clone()], Some(10));
    let chain = chain(vec![ordered(&["a/v"])], &built);

    let mut routed = open(&chain, pcm("Aaaa bbbb. Cccc dddd.")).await.unwrap();

    assert_eq!(rest(&mut routed.value).await, (b"aabb".to_vec(), None));
    let codes = outcomes(routed.value.later_attempts());
    assert_eq!(
        codes,
        [
            ("a/v".to_owned(), "provider_error"),
            ("a/v".to_owned(), "ok")
        ]
    );
    assert_eq!(routed.value.provider_requests(), ["call-1", "call-3"]);
    let heard: Vec<_> = speaker.heard().into_iter().map(|call| call.input).collect();
    assert_eq!(heard, ["Aaaa bbbb.", "Cccc dddd.", "Cccc dddd."]);
}

#[tokio::test(start_paused = true)]
async fn a_later_piece_that_cannot_be_retried_breaks_the_speech_once() {
    let speaker = Arc::new(ScriptedSpeech::new([
        vec![Beat::audio(b"aa")],
        vec![Beat::fail(ErrorKind::Auth)],
    ]));
    let chain = chain(
        vec![ordered(&["a/v"])],
        &providers(vec![speaker], Some(10)),
    );

    let mut routed = open(&chain, pcm("Aaaa bbbb. Cccc dddd.")).await.unwrap();
    let (audio, error) = rest(&mut routed.value).await;

    assert_eq!(audio, b"aa");
    assert_eq!(error.unwrap(), ErrorKind::Auth);
    assert_eq!(
        outcomes(routed.value.later_attempts()),
        [("a/v".to_owned(), "provider_auth")]
    );
    assert!(cooling(&chain), "a rejected key is set aside");
}

#[tokio::test(start_paused = true)]
async fn a_piece_at_another_rate_is_never_played() {
    let speaker = Arc::new(ScriptedSpeech::new([
        vec![Beat::audio(&wav(8_000, b"aa"))],
        vec![Beat::audio(&wav(16_000, b"bb"))],
    ]));
    let built = providers(vec![speaker], Some(10));
    let chain = chain(vec![ordered(&["a/v"])], &built);

    let mut routed = open(&chain, request("Aaaa bbbb. Cccc dddd."))
        .await
        .unwrap();
    let (audio, error) = rest(&mut routed.value).await;

    assert_eq!(audio[44..], *b"aa");
    assert_eq!(error.unwrap(), ErrorKind::InvalidResponse);
}

/// Leaving ends the call. It says nothing against the target: it had
/// answered, which clears the failures before it.
#[tokio::test(start_paused = true)]
async fn a_reader_that_leaves_ends_the_call_and_is_no_failure() {
    let breaks = || vec![Beat::audio(b"aa"), Beat::fail(ErrorKind::Transport)];
    let endless = vec![Beat::audio(b"aa"), Beat::wait(500), Beat::audio(b"bb")];
    let speaker = Arc::new(ScriptedSpeech::new([
        breaks(),
        breaks(),
        endless,
        breaks(),
        breaks(),
    ]));
    let built = providers(vec![speaker.clone()], None);
    let chain = chain(vec![ordered(&["a/v"])], &built);

    for number in 0..5 {
        let mut routed = open(&chain, pcm("Hello.")).await.unwrap();
        if number == 2 {
            routed.value.next().await.unwrap();
            assert_eq!(speaker.open(), 1);
            drop(routed);
            assert_eq!(speaker.open(), 0);
        } else {
            rest(&mut routed.value).await;
        }
        assert!(!cooling(&chain), "after request {number}");
    }
}

/// `a` is the faster to a first sound and the slower to a whole answer; each
/// kind of request goes to the target that is fast for it.
#[tokio::test(start_paused = true)]
async fn first_sounds_and_whole_answers_are_timed_apart() {
    let early = vec![Beat::wait(100), Beat::audio(b"aa"), Beat::wait(900)];
    let late = vec![Beat::wait(500), Beat::audio(b"bb")];
    let built = providers(
        vec![
            Arc::new(ScriptedSpeech::always(early)),
            Arc::new(ScriptedSpeech::always(late)),
        ],
        None,
    );
    let steps = vec![step(&["a/v", "b/v"], Strategy::Latency, None)];
    let chain = chain(steps, &built);
    for _ in 0..2 {
        open(&chain, pcm("Hello.")).await.unwrap();
        chain.synthesize(pcm("Hello."), &FULL).await.unwrap();
    }

    let streamed = open(&chain, pcm("Hello.")).await.unwrap();
    let whole = chain.synthesize(pcm("Hello."), &FULL).await.unwrap();

    assert_eq!(streamed.target, id("a", 0, "v"));
    assert_eq!(whole.target, id("b", 0, "v"));
}

#[tokio::test(start_paused = true)]
async fn tokens_are_those_of_the_complete_speech() {
    let one = Tokens {
        text_in: 3,
        audio_out: 50,
        ..Tokens::default()
    };
    let calls = [vec![Beat::audio(b"aa")], vec![Beat::audio(b"bb")]];
    let speaker = Arc::new(ScriptedSpeech::new(calls).counting(one));
    let built = providers(vec![speaker], Some(10));
    let chain = chain(vec![ordered(&["a/v"])], &built);
    let mut routed = open(&chain, pcm("Aaaa bbbb. Cccc dddd.")).await.unwrap();

    assert_eq!(routed.value.next().await.unwrap().unwrap(), "aa");
    assert_eq!(routed.value.next().await.unwrap().unwrap(), "bb");
    assert_eq!(routed.value.tokens(), None);
    assert_eq!(routed.value.next().await.unwrap(), None);
    assert_eq!(routed.value.tokens(), Some(one.plus(one)));
}

#[tokio::test(start_paused = true)]
async fn a_speech_to_text_chain_cannot_speak() {
    let fake = routing_fake::Fake::new("a", []);
    let built = routing_fake::providers(&[("a", &[&fake])]);
    let chain = routing_fake::stt_chain(vec![ordered(&["a/v"])], &effective(), &built);

    let error = open(&chain, pcm("Hello.")).await.unwrap_err();

    assert_eq!(error.code(), "chain_kind_mismatch");
}
