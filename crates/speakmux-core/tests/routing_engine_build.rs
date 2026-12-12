//! Building a chain from its configuration and the built providers: how a
//! step's targets expand, and what cannot be built.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::sync::Arc;

use routing_fake::{
    FULL, Fake, both, chain_config, effective, fail_with, id, ok, ordered, providers, step,
    stt_chain, stt_request,
};
use speakmux_core::config::{ChainKind, Strategy, load};
use speakmux_core::routing::chain::{Chain, ChainBuildError, Provider, Providers};
use speakmux_core::speech::{ErrorKind, ProviderError, SttProvider, TtsProvider};
use tokio::time::Instant;

fn build(
    kind: ChainKind,
    targets: &[&str],
    providers: &Providers,
) -> Result<Chain, ChainBuildError> {
    let config = chain_config(kind, 1_000, vec![ordered(targets)]);
    Chain::new("c", &config, &effective(), providers)
}

#[test]
fn a_written_target_stands_for_one_target_per_credential() {
    let fakes: Vec<_> = (0..4).map(|_| Fake::new("f", [])).collect();
    let providers = providers(&[
        ("groq", &[&fakes[0], &fakes[1]]),
        ("deepgram", &[&fakes[2]]),
    ]);
    let steps = vec![
        step(&["groq/a", "deepgram/b"], Strategy::Latency, Some(500)),
        ordered(&["deepgram/b", "groq/c/d"]),
    ];

    let chain = stt_chain(steps, &effective(), &providers);

    assert_eq!(
        chain.targets(),
        [
            vec![
                id("groq", 0, "a"),
                id("groq", 1, "a"),
                id("deepgram", 0, "b")
            ],
            vec![
                id("deepgram", 0, "b"),
                id("groq", 0, "c/d"),
                id("groq", 1, "c/d")
            ],
        ]
    );
    assert_eq!(chain.name(), "test");
}

#[test]
fn a_step_that_names_a_provider_without_built_targets_cannot_be_built() {
    let fake = Fake::new("f", []);
    let known = providers(&[("groq", &[&fake])]);
    let empty = Providers::new().with("groq", Strategy::Ordered, Vec::new());

    for providers in [&Providers::new(), &empty] {
        let error = build(ChainKind::Stt, &["groq/a"], providers).unwrap_err();
        assert_eq!(
            error,
            ChainBuildError::NoProvider {
                chain: "c".to_owned(),
                provider: "groq".to_owned()
            }
        );
        assert_eq!(
            error.to_string(),
            "chain `c`: no provider was built for the entry `groq`"
        );
    }
    let error = build(ChainKind::Stt, &["groq/a", "deepgram/b"], &known).unwrap_err();
    assert!(error.to_string().contains("`deepgram`"), "{error}");
}

#[test]
fn a_target_that_cannot_serve_the_kind_of_the_chain_cannot_be_built() {
    let fake = Fake::new("f", []);
    let only_stt = Provider {
        stt: Some(Arc::clone(&fake) as Arc<dyn SttProvider>),
        tts: None,
    };
    let only_tts = Provider {
        stt: None,
        tts: Some(Arc::clone(&fake) as Arc<dyn TtsProvider>),
    };
    let providers = Providers::new()
        .with("listens", Strategy::Ordered, vec![both(&fake), only_stt])
        .with("speaks", Strategy::Ordered, vec![only_tts]);

    assert!(build(ChainKind::Stt, &["listens/m"], &providers).is_ok());
    assert!(build(ChainKind::Tts, &["speaks/m"], &providers).is_ok());

    let error = build(ChainKind::Tts, &["listens/m"], &providers).unwrap_err();
    assert_eq!(
        error,
        ChainBuildError::WrongKind {
            chain: "c".to_owned(),
            target: id("listens", 1, "m"),
            kind: ChainKind::Tts
        }
    );
    assert_eq!(
        error.to_string(),
        "chain `c` is of kind `tts` and its target `listens/m#2` has no `tts` side"
    );
    let error = build(ChainKind::Stt, &["listens/m", "speaks/m"], &providers).unwrap_err();
    assert_eq!(
        error.to_string(),
        "chain `c` is of kind `stt` and its target `speaks/m` has no `stt` side"
    );
}

#[test]
fn a_chain_without_a_target_cannot_be_built() {
    let fake = Fake::new("f", []);
    let providers = providers(&[("groq", &[&fake])]);
    let no_steps = chain_config(ChainKind::Stt, 1_000, Vec::new());
    let empty_step = chain_config(
        ChainKind::Stt,
        1_000,
        vec![ordered(&["groq/a"]), ordered(&[])],
    );

    for config in [no_steps, empty_step] {
        let error = Chain::new("c", &config, &effective(), &providers).unwrap_err();
        assert_eq!(
            error,
            ChainBuildError::NoTargets {
                chain: "c".to_owned()
            }
        );
        assert!(error.to_string().contains("chain `c`"), "{error}");
    }
}

/// A mark in every place of a provider where a secret could be: what the
/// adapter holds, and what a provider says when it fails.
const SECRET: &str = "sk-marker-4f1d9c";

/// Nothing that is built prints what a provider holds or said: not a built
/// provider, not the providers of a configuration, not a chain, before or
/// after it made calls that failed, and not what a request reports.
#[tokio::test(start_paused = true)]
async fn nothing_that_is_built_prints_what_a_provider_holds_or_says() {
    let said = || fail_with(ProviderError::new(ErrorKind::Auth, SECRET));
    let fake = Fake::new(SECRET, [said(), said()]);
    let providers = providers(&[("groq", &[&fake])]);
    let chain = stt_chain(vec![ordered(&["groq/a"])], &effective(), &providers);
    let mut printed = vec![
        format!("{:?}", both(&fake)),
        format!("{providers:?}"),
        format!("{chain:?}"),
    ];

    let exhausted = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
    assert_eq!(fake.calls(), 1, "the provider did say it");
    printed.extend([
        format!("{chain:?}"),
        format!("{exhausted:?}"),
        exhausted.to_string(),
        format!("{:?}", exhausted.attempts()),
        format!("{:?}", chain.state(&id("groq", 0, "a"), Instant::now())),
    ]);

    for text in &printed {
        assert!(!text.contains(SECRET), "{text}");
        assert!(!text.contains("marker"), "{text}");
    }
    assert_eq!(printed[0], "Provider { stt: true, tts: true }");
    // What is printed names the entry and the target, so that it is of use.
    assert!(printed[1].contains("groq"), "{}", printed[1]);
    assert!(printed[2].contains("groq"), "{}", printed[2]);
}

/// A chain is built from a loaded configuration: the chain's table, its
/// effective switches and the providers.
#[tokio::test(start_paused = true)]
async fn a_chain_is_built_from_a_loaded_configuration() {
    let text = r#"
[providers.groq]
credentials = ["env:GROQ_KEY_1", "env:GROQ_KEY_2"]
strategy = "round_robin"

[chains.default-stt]
kind = "stt"
deadline_ms = 20000

[[chains.default-stt.steps]]
targets = ["groq/whisper-large-v3-turbo"]

[chains.default-stt.fallback]
enabled = false
"#;
    let config = load(text, "config.toml").unwrap();
    let keys = [Fake::new("key 1", [ok()]), Fake::new("key 2", [ok()])];
    let providers = Providers::new().with(
        "groq",
        config.providers["groq"].strategy,
        keys.iter().map(both).collect(),
    );

    let chain = Chain::new(
        "default-stt",
        &config.chains["default-stt"],
        &config.effective("default-stt").unwrap(),
        &providers,
    )
    .unwrap();

    for (round, expected) in ["key 1", "key 2"].into_iter().enumerate() {
        let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();
        assert_eq!(routed.value.text, expected);
        assert_eq!(routed.target, id("groq", round, "whisper-large-v3-turbo"));
        let seen = keys[round].seen();
        assert_eq!(seen.len(), 1, "round {round}");
        assert_eq!(seen[0].model, "whisper-large-v3-turbo");
    }
    assert_eq!([keys[0].calls(), keys[1].calls()], [1, 1]);
}
