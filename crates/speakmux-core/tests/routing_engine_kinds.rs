//! The chain engine and the two kinds of request: text to speech goes
//! through the same loop as speech to text, and a request of the wrong kind
//! is an error. Time is paused in every test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use routing_fake::{
    FULL, Fake, chain_config, effective, fail, id, ms, ok, ok_after, ordered, outcomes, providers,
    stt_chain, stt_request, tts_request,
};
use speakmux_core::config::{ChainKind, ChunkingConfig, LanguageConfig};
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

#[tokio::test(start_paused = true)]
async fn a_request_for_the_other_kind_of_chain_is_an_error_and_calls_nothing() {
    let a = Fake::new("a", [ok(), ok()]);
    let providers = providers(&[("one", &[&a])]);
    let stt = stt_chain(vec![ordered(&["one/m"])], &effective(), &providers);
    let config = chain_config(ChainKind::Tts, 60_000, vec![ordered(&["one/voice-model"])]);
    let tts = Chain::new(
        "speak",
        &config,
        &effective(),
        &providers,
        ChunkingConfig::default(),
        LanguageConfig::default(),
    )
    .unwrap();

    let wrong = stt.synthesize(tts_request(), &FULL).await.unwrap_err();
    assert!(
        matches!(
            wrong,
            ChainError::WrongKind {
                chain: ChainKind::Stt,
                asked: ChainKind::Tts
            }
        ),
        "{wrong:?}"
    );
    assert!(wrong.attempts().is_empty());
    assert_eq!(wrong.code(), "chain_kind_mismatch");
    assert!(wrong.to_string().contains("stt"), "{wrong}");
    let wrong = tts.transcribe(stt_request(), &FULL).await.unwrap_err();
    assert!(
        matches!(
            wrong,
            ChainError::WrongKind {
                chain: ChainKind::Tts,
                asked: ChainKind::Stt
            }
        ),
        "{wrong:?}"
    );
    assert_eq!(a.calls(), 0);

    let spoken = tts.synthesize(tts_request(), &FULL).await.unwrap();
    assert_eq!(&spoken.value.audio[..], b"a");
    assert_eq!(spoken.target, id("one", 0, "voice-model"));
    assert_eq!(a.seen()[0].model, "voice-model");
    assert_eq!(stt.kind(), ChainKind::Stt);
    assert_eq!(tts.kind(), ChainKind::Tts);
    assert_eq!(tts.name(), "speak");
}

#[tokio::test(start_paused = true)]
async fn text_to_speech_goes_through_the_same_loop() {
    let a = Fake::new(
        "a",
        [fail(ErrorKind::Transport), fail(ErrorKind::Transport)],
    );
    let b = Fake::new("b", [ok_after(5)]);
    let providers = providers(&[("one", &[&a]), ("two", &[&b])]);
    let config = chain_config(ChainKind::Tts, 60_000, vec![ordered(&["one/v", "two/w"])]);
    let chain = Chain::new(
        "speak",
        &config,
        &effective(),
        &providers,
        ChunkingConfig::default(),
        LanguageConfig::default(),
    )
    .unwrap();
    let start = Instant::now();

    let routed = chain.synthesize(tts_request(), &FULL).await.unwrap();

    assert_eq!(&routed.value.audio[..], b"b");
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("one/v".to_owned(), "provider_error"),
            ("one/v".to_owned(), "provider_error"),
            ("two/w".to_owned(), "ok")
        ]
    );
    assert_eq!(a.times(start), [ms(0), ms(100)], "one retry after its wait");
    assert_eq!(b.times(start), [ms(100)]);
}
