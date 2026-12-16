//! Speech with a language: the language is checked once for a written
//! target, before the text is cut, and every piece goes to a target that
//! passed it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;
mod routing_speaker;

use routing_fake::{FULL, chain_config, effective, ok, ordered, outcomes};
use routing_speaker::{Speaker, request, speaking};
use speakmux_core::config::{ChainKind, ChunkingConfig, LanguageConfig, Strategy};
use speakmux_core::routing::chain::{Chain, ModelInfo, Providers};
use speakmux_core::routing::limits::Limits;
use speakmux_core::speech::TtsRequest;

const TEXT: &str = "Hello there. Good day. See you soon.";

/// `a/v` takes 14 characters at a time and speaks English only; `b/v` has
/// no limits.
fn chain(a: &std::sync::Arc<Speaker>, b: &std::sync::Arc<Speaker>) -> Chain {
    let providers = Providers::new()
        .with("a", Strategy::Ordered, vec![speaking(a)])
        .with("b", Strategy::Ordered, vec![speaking(b)])
        .with_model(
            "a",
            ModelInfo {
                id: "v".to_owned(),
                kind: ChainKind::Tts,
                limits: Limits {
                    max_chars: Some(14),
                    languages: vec!["en".to_owned()],
                    ..Limits::default()
                },
            },
        );
    let config = chain_config(ChainKind::Tts, 60_000, vec![ordered(&["a/v", "b/v"])]);
    Chain::new(
        "speak",
        &config,
        &effective(),
        &providers,
        ChunkingConfig::default(),
        LanguageConfig::default(),
    )
    .unwrap()
}

fn in_language(language: &str) -> TtsRequest {
    TtsRequest {
        language: Some(language.to_owned()),
        ..request(TEXT)
    }
}

#[tokio::test(start_paused = true)]
async fn a_listed_language_is_spoken_in_pieces_by_the_first_target() {
    let (a, b) = (Speaker::new([ok(), ok(), ok(), ok()]), Speaker::new([]));
    let chain = chain(&a, &b);

    let routed = chain.synthesize(in_language("en-GB"), &FULL).await.unwrap();

    assert_eq!(routed.target.to_string(), "a/v");
    assert_eq!(a.heard(), ["Hello there.", "Good day.", "See you soon."]);
    assert!(b.heard().is_empty());
}

/// A language the first target does not list is refused before the text is
/// cut: no piece is sent, and the second target speaks the whole text.
#[tokio::test(start_paused = true)]
async fn an_unlisted_language_is_refused_before_the_text_is_cut() {
    let (a, b) = (Speaker::new([]), Speaker::new([ok()]));
    let chain = chain(&a, &b);

    let routed = chain.synthesize(in_language("hi"), &FULL).await.unwrap();

    assert_eq!(routed.target.to_string(), "b/v");
    assert!(a.heard().is_empty());
    assert_eq!(b.heard(), [TEXT]);
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/v".to_owned(), "unsupported_language"),
            ("b/v".to_owned(), "ok")
        ]
    );
}
