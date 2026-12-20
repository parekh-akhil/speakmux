//! A target whose model does not list the language of the request is refused
//! before a call, as a limit is: the chain moves on, the target's health is
//! left alone, and the refusal is in the trace.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::sync::Arc;

use routing_fake::{
    FULL, Fake, chain_config, effective, id, ok, ordered, outcomes, providers, stt_request,
};
use speakmux_core::config::{ChainKind, Effective, FallbackConfig, LanguageConfig};
use speakmux_core::routing::chain::{Chain, GatewaySettings, ModelInfo, Providers};
use speakmux_core::routing::health::State;
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::SttRequest;
use tokio::time::Instant;

fn english_only(built: Providers) -> Providers {
    built.with_model(
        "a",
        ModelInfo {
            id: "m".to_owned(),
            kind: ChainKind::Stt,
            limits: Limits {
                languages: vec!["en".to_owned()],
                ..Limits::default()
            },
        },
    )
}

fn chain(targets: &[&str], language: LanguageConfig, built: &Providers) -> Chain {
    chain_with(targets, language, effective(), built)
}

fn chain_with(
    targets: &[&str],
    language: LanguageConfig,
    effective: Effective,
    built: &Providers,
) -> Chain {
    let config = chain_config(ChainKind::Stt, 60_000, vec![ordered(targets)]);
    Chain::new(
        "test",
        &config,
        &effective,
        built,
        Arc::new(GatewaySettings {
            language,
            ..GatewaySettings::default()
        }),
    )
    .unwrap()
}

fn in_hindi() -> SttRequest {
    SttRequest {
        language: Some("hi".to_owned()),
        ..stt_request()
    }
}

#[tokio::test(start_paused = true)]
async fn the_first_target_is_refused_for_the_language_and_the_second_answers() {
    let (a, b) = (Fake::new("a", [ok()]), Fake::new("b", [ok()]));
    let built = english_only(providers(&[("a", &[&a]), ("b", &[&b])]));
    let chain = chain(&["a/m", "b/m"], LanguageConfig::default(), &built);

    let routed = chain.transcribe(in_hindi(), &FULL).await.unwrap();

    assert_eq!(routed.target.to_string(), "b/m");
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/m".to_owned(), "unsupported_language"),
            ("b/m".to_owned(), "ok")
        ]
    );
    assert_eq!((a.calls(), b.calls()), (0, 1));
    // The refusal is no failure of the target.
    assert_eq!(
        chain.state(&id("a", 0, "m"), Instant::now()),
        State::Available
    );
}

#[tokio::test(start_paused = true)]
async fn a_listed_language_or_none_is_called() {
    for language in [Some("en"), Some("en-GB"), None] {
        let (a, b) = (Fake::new("a", [ok()]), Fake::new("b", [ok()]));
        let built = english_only(providers(&[("a", &[&a]), ("b", &[&b])]));
        let chain = chain(&["a/m", "b/m"], LanguageConfig::default(), &built);
        let request = SttRequest {
            language: language.map(str::to_owned),
            ..stt_request()
        };

        let routed = chain.transcribe(request, &FULL).await.unwrap();

        assert_eq!(routed.target.to_string(), "a/m", "{language:?}");
        assert_eq!((a.calls(), b.calls()), (1, 0));
    }
}

#[tokio::test(start_paused = true)]
async fn enforce_off_calls_the_target() {
    let (a, b) = (Fake::new("a", [ok()]), Fake::new("b", [ok()]));
    let built = english_only(providers(&[("a", &[&a]), ("b", &[&b])]));
    let off = LanguageConfig {
        enforce: false,
        ..LanguageConfig::default()
    };
    let chain = chain(&["a/m", "b/m"], off, &built);

    let routed = chain.transcribe(in_hindi(), &FULL).await.unwrap();

    assert_eq!(routed.target.to_string(), "a/m");
    assert_eq!((a.calls(), b.calls()), (1, 0));
}

/// When every target refuses for the language, the request ends with that
/// code, and no call was made.
#[tokio::test(start_paused = true)]
async fn all_targets_refusing_for_the_language_end_with_its_code() {
    let a = Fake::new("a", []);
    let built = english_only(providers(&[("a", &[&a])]));
    let chain = chain(&["a/m"], LanguageConfig::default(), &built);

    let error = chain.transcribe(in_hindi(), &FULL).await.unwrap_err();

    assert!(matches!(error, ChainError::Refused { .. }), "{error:?}");
    assert_eq!(error.code(), "unsupported_language");
    assert_eq!(a.calls(), 0);
}

/// The refusal follows `on_unsupported` as any other of its group does.
#[tokio::test(start_paused = true)]
async fn the_refusal_follows_the_switch_for_unsupported() {
    let (a, b) = (Fake::new("a", []), Fake::new("b", [ok()]));
    let built = english_only(providers(&[("a", &[&a]), ("b", &[&b])]));
    let stopping = Effective {
        fallback: FallbackConfig {
            on_unsupported: false,
            ..effective().fallback
        },
        ..effective()
    };
    let chain = chain_with(&["a/m", "b/m"], LanguageConfig::default(), stopping, &built);

    let error = chain.transcribe(in_hindi(), &FULL).await.unwrap_err();

    assert!(matches!(error, ChainError::Stopped { .. }), "{error:?}");
    assert_eq!(error.code(), "unsupported_language");
    assert_eq!((a.calls(), b.calls()), (0, 0));
}
