//! Text longer than a target accepts is spoken by that target in pieces,
//! one call per piece, and the answers are joined.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use routing_fake::{
    Answer, FULL, chain_config, effective, fail, ms, ok, ok_after, ordered, outcomes, step,
};
use speakmux_core::config::{ChainKind, Effective, Strategy};
use speakmux_core::routing::chain::{Chain, ModelInfo, Provider, Providers};
use speakmux_core::routing::health::State;
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, Speech, TtsProvider, TtsRequest, Voice,
};

/// A speaker that answers each call with the next item of its script and
/// speaks the text it was sent as WAV: each byte of the text twice, as one
/// 16-bit sample, at `rate`.
struct Speaker {
    rate: u32,
    script: Mutex<VecDeque<Answer>>,
    heard: Mutex<Vec<String>>,
}

impl Speaker {
    fn new(script: impl IntoIterator<Item = Answer>) -> Arc<Self> {
        Self::at(8_000, script)
    }

    fn at(rate: u32, script: impl IntoIterator<Item = Answer>) -> Arc<Self> {
        Arc::new(Self {
            rate,
            script: Mutex::new(script.into_iter().collect()),
            heard: Mutex::new(Vec::new()),
        })
    }

    /// The text of every call, in order.
    fn heard(&self) -> Vec<String> {
        self.heard.lock().unwrap().clone()
    }
}

#[async_trait]
impl TtsProvider for Speaker {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        self.heard.lock().unwrap().push(request.input.clone());
        let next = self.script.lock().unwrap().pop_front();
        let (delay, result) = next.expect("the script has an answer left");
        tokio::time::sleep(delay).await;
        result?;
        Ok(Speech {
            audio: Bytes::from(wav(self.rate, &samples(&request.input))),
            format: request.format,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

/// The samples a speaker gives for `text`.
fn samples(text: &str) -> Vec<u8> {
    text.bytes().flat_map(|byte| [byte, byte]).collect()
}

/// Mono 16-bit WAV with the canonical 44-byte header.
fn wav(rate: u32, samples: &[u8]) -> Vec<u8> {
    let length = u32::try_from(samples.len()).unwrap();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + length).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(samples);
    out
}

fn speaking(speaker: &Arc<Speaker>) -> Provider {
    Provider {
        stt: None,
        tts: Some(Arc::clone(speaker) as Arc<dyn TtsProvider>),
    }
}

/// Entries named as given, each with one speaker, the first with
/// `max_chars` on its model `v`.
fn built(entries: &[(&str, &Arc<Speaker>)], max_chars: u32) -> Providers {
    let limited = ModelInfo {
        id: "v".to_owned(),
        kind: ChainKind::Tts,
        limits: Limits {
            max_chars: Some(max_chars),
            ..Limits::default()
        },
    };
    let providers = entries
        .iter()
        .fold(Providers::new(), |providers, (name, speaker)| {
            providers.with(name, Strategy::Ordered, vec![speaking(speaker)])
        });
    providers.with_model(entries[0].0, limited)
}

fn chain(targets: &[&str], effective: &Effective, providers: &Providers) -> Chain {
    let config = chain_config(ChainKind::Tts, 60_000, vec![ordered(targets)]);
    Chain::new("speak", &config, effective, providers, true).unwrap()
}

fn request(text: &str) -> TtsRequest {
    TtsRequest {
        model: "the-model-of-the-request".to_owned(),
        input: text.to_owned(),
        voice: "a-voice".to_owned(),
        language: None,
        format: AudioFormat::Wav,
        speed: None,
    }
}

/// Three sentences of ten characters each.
const THREE: &str = "Aaaa bbbb. Cccc dddd. Eeee ffff.";
const PIECES: [&str; 3] = ["Aaaa bbbb.", "Cccc dddd.", "Eeee ffff."];

fn ok_trace(target: &str, count: usize) -> Vec<(String, &'static str)> {
    vec![(target.to_owned(), "ok"); count]
}

/// Three pieces go to the same target in order, with the same voice, and
/// the answer is their audio joined: one header, then the samples of each
/// piece in order. Each call is an attempt of its own, with its own time.
#[tokio::test(start_paused = true)]
async fn text_three_times_the_limit_is_spoken_in_three_calls_and_joined() {
    let speaker = Speaker::new([ok_after(100), ok_after(200), ok_after(300)]);
    let chain = chain(&["a/v"], &effective(), &built(&[("a", &speaker)], 10));

    let routed = chain.synthesize(request(THREE), &FULL).await.unwrap();

    assert_eq!(speaker.heard(), PIECES);
    let all: Vec<u8> = PIECES.iter().flat_map(|piece| samples(piece)).collect();
    assert_eq!(routed.value.audio, wav(8_000, &all));
    assert_eq!(routed.value.format, AudioFormat::Wav);
    assert_eq!(outcomes(&routed.attempts), ok_trace("a/v", 3));
    let times: Vec<_> = routed
        .attempts
        .iter()
        .map(|attempt| attempt.latency)
        .collect();
    assert_eq!(times, [ms(100), ms(200), ms(300)]);
}

/// A piece that fails with an error worth retrying is sent again on its
/// own; the pieces before it are not.
#[tokio::test(start_paused = true)]
async fn a_failed_piece_is_retried_alone() {
    let speaker = Speaker::new([ok(), fail(ErrorKind::Transport), ok(), ok()]);
    let chain = chain(&["a/v"], &effective(), &built(&[("a", &speaker)], 10));

    let routed = chain.synthesize(request(THREE), &FULL).await.unwrap();

    assert_eq!(
        speaker.heard(),
        [PIECES[0], PIECES[1], PIECES[1], PIECES[2]]
    );
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/v".to_owned(), "ok"),
            ("a/v".to_owned(), "provider_error"),
            ("a/v".to_owned(), "ok"),
            ("a/v".to_owned(), "ok"),
        ]
    );
}

/// `max_attempts` counts per piece: a target that gives up on the second
/// piece fails, and the next target is sent the whole text.
#[tokio::test(start_paused = true)]
async fn a_target_that_gives_up_on_a_piece_moves_the_chain_on_with_the_whole_text() {
    let first = Speaker::new([
        fail(ErrorKind::Transport),
        ok(),
        fail(ErrorKind::Transport),
        fail(ErrorKind::Transport),
    ]);
    let second = Speaker::new([ok()]);
    let providers = built(&[("a", &first), ("b", &second)], 10);
    let chain = chain(&["a/v", "b/v"], &effective(), &providers);

    let routed = chain.synthesize(request(THREE), &FULL).await.unwrap();

    assert_eq!(first.heard(), [PIECES[0], PIECES[0], PIECES[1], PIECES[1]]);
    assert_eq!(second.heard(), [THREE]);
    assert_eq!(routed.target.to_string(), "b/v");
    assert_eq!(routed.value.audio, wav(8_000, &samples(THREE)));
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/v".to_owned(), "provider_error"),
            ("a/v".to_owned(), "ok"),
            ("a/v".to_owned(), "provider_error"),
            ("a/v".to_owned(), "provider_error"),
            ("b/v".to_owned(), "ok"),
        ]
    );
}

/// The pieces share the time of their step: the third is cut when the
/// step's time is over, the target fails as cut by the deadline, and the
/// next step's target speaks the whole text.
#[tokio::test(start_paused = true)]
async fn the_deadline_covers_all_pieces_together() {
    let slow = Speaker::new([ok_after(400), ok_after(400), ok_after(5_000)]);
    let other = Speaker::new([ok_after(10)]);
    let providers = built(&[("a", &slow), ("b", &other)], 10);
    let steps = vec![
        step(&["a/v"], Strategy::Ordered, Some(1_000)),
        ordered(&["b/v"]),
    ];
    let config = chain_config(ChainKind::Tts, 60_000, steps);
    let chain = Chain::new("speak", &config, &effective(), &providers, true).unwrap();
    let start = tokio::time::Instant::now();

    let routed = chain.synthesize(request(THREE), &FULL).await.unwrap();

    assert_eq!(slow.heard(), PIECES);
    assert_eq!(other.heard(), [THREE]);
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/v".to_owned(), "ok"),
            ("a/v".to_owned(), "ok"),
            ("a/v".to_owned(), "provider_timeout"),
            ("b/v".to_owned(), "ok"),
        ]
    );
    assert_eq!(routed.attempts[2].latency, ms(200));
    assert_eq!(start.elapsed(), ms(1_010));
}

/// A piece is never started once the step's time is over, even when the
/// piece before ended in time: the first piece answers just as the step
/// ends, so the second is not sent and the target fails.
#[tokio::test(start_paused = true)]
async fn no_piece_starts_once_the_step_is_over() {
    let slow = Speaker::new([ok_after(1_000)]);
    let other = Speaker::new([ok()]);
    let providers = built(&[("a", &slow), ("b", &other)], 10);
    let steps = vec![
        step(&["a/v"], Strategy::Ordered, Some(1_000)),
        ordered(&["b/v"]),
    ];
    let config = chain_config(ChainKind::Tts, 60_000, steps);
    let chain = Chain::new("speak", &config, &effective(), &providers, true).unwrap();

    let routed = chain.synthesize(request(THREE), &FULL).await.unwrap();

    assert_eq!(slow.heard(), [PIECES[0]]);
    assert_eq!(other.heard(), [THREE]);
    assert_eq!(
        outcomes(&routed.attempts),
        [("a/v".to_owned(), "ok"), ("b/v".to_owned(), "ok")]
    );
}

/// Hindi text breaks after a danda.
#[tokio::test(start_paused = true)]
async fn hindi_text_is_split_at_its_dandas() {
    let text = "नमस्ते दुनिया। आप कैसे हैं। धन्यवाद।";
    let speaker = Speaker::new([ok(), ok(), ok()]);
    let chain = chain(&["a/v"], &effective(), &built(&[("a", &speaker)], 14));

    let routed = chain.synthesize(request(text), &FULL).await.unwrap();

    assert_eq!(speaker.heard(), ["नमस्ते दुनिया।", "आप कैसे हैं।", "धन्यवाद।"]);
    assert_eq!(outcomes(&routed.attempts), ok_trace("a/v", 3));
}

/// With `[chunking]` off, text over the limit is refused for that target
/// without a call, and the chain moves on.
#[tokio::test(start_paused = true)]
async fn with_chunking_off_text_over_the_limit_is_refused() {
    let limited = Speaker::new([]);
    let other = Speaker::new([ok()]);
    let providers = built(&[("a", &limited), ("b", &other)], 10);
    let config = chain_config(ChainKind::Tts, 60_000, vec![ordered(&["a/v", "b/v"])]);
    let chain = Chain::new("speak", &config, &effective(), &providers, false).unwrap();

    let routed = chain.synthesize(request(THREE), &FULL).await.unwrap();

    assert!(limited.heard().is_empty());
    assert_eq!(other.heard(), [THREE]);
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/v".to_owned(), "input_too_large"),
            ("b/v".to_owned(), "ok")
        ]
    );
}

/// Speech in a format that cannot be joined is refused for a target whose
/// limit the text is over.
#[tokio::test(start_paused = true)]
async fn a_format_that_cannot_be_joined_is_refused_as_too_large() {
    let limited = Speaker::new([]);
    let chain = chain(&["a/v"], &effective(), &built(&[("a", &limited)], 10));
    let mp3 = TtsRequest {
        format: AudioFormat::Mp3,
        ..request(THREE)
    };

    let error = chain.synthesize(mp3, &FULL).await.unwrap_err();

    assert!(limited.heard().is_empty());
    assert_eq!(
        outcomes(error.attempts()),
        [("a/v".to_owned(), "input_too_large")]
    );
}

/// Text that is empty or only whitespace is the caller's error: refused
/// before any call, with or without a limit, and the chain stops.
#[tokio::test(start_paused = true)]
async fn text_without_anything_to_speak_is_refused_without_a_call() {
    let limited = Speaker::new([]);
    let unlimited = Speaker::new([]);
    let providers = built(&[("a", &limited), ("b", &unlimited)], 10);
    for targets in [&["a/v", "b/v"], &["b/v", "a/v"]] {
        let chain = chain(targets, &effective(), &providers);
        for text in ["", "   ", " \n\t "] {
            let error = chain.synthesize(request(text), &FULL).await.unwrap_err();
            let ChainError::Stopped { error: cause, .. } = &error else {
                panic!("{error:?}");
            };
            assert_eq!(cause.kind(), ErrorKind::InvalidRequest);
            assert_eq!(error.attempts().len(), 1);
            assert_eq!(error.attempts()[0].outcome, Err("invalid_request"));
        }
    }
    assert!(limited.heard().is_empty() && unlimited.heard().is_empty());
}

/// Pieces whose audio cannot be joined are an answer the target got wrong:
/// one attempt of its own, `provider_error` with no time, and the chain
/// moves on. An answer that cannot be used is not the provider's fault, so
/// the target is not set aside for it.
#[tokio::test(start_paused = true)]
async fn pieces_that_cannot_be_joined_fail_the_target() {
    // The target's calls go in turn to a speaker at 8 kHz and one at
    // 16 kHz, so its pieces differ in sample rate.
    let alternating = Arc::new(Alternating {
        speakers: [Speaker::new([ok(), ok()]), Speaker::at(16_000, [ok()])],
        next: Mutex::new(0),
    });
    let other = Speaker::new([ok()]);
    let providers = built(&[("a", &other), ("b", &other)], 10).with(
        "a",
        Strategy::Ordered,
        vec![Provider {
            stt: None,
            tts: Some(alternating as Arc<dyn TtsProvider>),
        }],
    );
    let chain = chain(&["a/v", "b/v"], &effective(), &providers);

    let routed = chain.synthesize(request(THREE), &FULL).await.unwrap();

    assert_eq!(routed.target.to_string(), "b/v");
    let mut expected = ok_trace("a/v", 3);
    expected.push(("a/v".to_owned(), "provider_error"));
    expected.push(("b/v".to_owned(), "ok"));
    assert_eq!(outcomes(&routed.attempts), expected);
    assert!(routed.attempts[3].latency.is_zero());
    assert_eq!(other.heard(), [THREE]);
    let a = speakmux_core::routing::target::TargetId {
        provider: "a".to_owned(),
        credential: 0,
        model: "v".to_owned(),
    };
    let state = chain.state(&a, tokio::time::Instant::now());
    assert_eq!(state, State::Available);
}

/// A provider that passes each call to the next of its speakers in turn.
struct Alternating {
    speakers: [Arc<Speaker>; 2],
    next: Mutex<usize>,
}

#[async_trait]
impl TtsProvider for Alternating {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let turn = {
            let mut next = self.next.lock().unwrap();
            let turn = *next % 2;
            *next += 1;
            turn
        };
        self.speakers[turn].synthesize(request).await
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}
