//! Building a chain from its configuration and the built providers: how a
//! step's targets expand, and what cannot be built.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::sync::Arc;

use routing_fake::{
    FULL, Fake, both, chain_config, effective, error, fail_with, id, ok, ordered, providers, step,
    stt_chain, stt_request, tts_request,
};
use speakmux_core::config::{ChainKind, ChunkingConfig, LanguageConfig, Strategy, load};
use speakmux_core::routing::chain::{Chain, ChainBuildError, Provider, Providers, build_all};
use speakmux_core::routing::health::State;
use speakmux_core::speech::{ErrorKind, ProviderError, SttProvider, TtsProvider};
use tokio::time::Instant;

fn build(
    kind: ChainKind,
    targets: &[&str],
    providers: &Providers,
) -> Result<Chain, ChainBuildError> {
    let config = chain_config(kind, 1_000, vec![ordered(targets)]);
    Chain::new(
        "c",
        &config,
        &effective(),
        providers,
        ChunkingConfig::default(),
        LanguageConfig::default(),
    )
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
        let error = Chain::new(
            "c",
            &config,
            &effective(),
            &providers,
            ChunkingConfig::default(),
            LanguageConfig::default(),
        )
        .unwrap_err();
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

    let chain = Chain::from_config(&config, "default-stt", &providers).unwrap();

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

/// Two chains over one provider entry. `[health]` is off for the gateway
/// and `watched` turns it on for itself.
const TWO_CHAINS: &str = r#"
[providers.groq]
credentials = ["env:GROQ_KEY"]

[health]
enabled = false

[chains.plain]
kind = "stt"
deadline_ms = 1000

[[chains.plain.steps]]
targets = ["groq/a-model"]

[chains.watched]
kind = "tts"
deadline_ms = 2000

[[chains.watched.steps]]
targets = ["groq/a-voice-model"]

[chains.watched.health]
enabled = true
"#;

/// A chain built by its name runs with the sections that apply to it: the
/// gateway's, and its own table where it sets a field.
#[tokio::test(start_paused = true)]
async fn a_chain_built_by_name_has_its_own_table_and_its_effective_sections() {
    let config = load(TWO_CHAINS, "config.toml").unwrap();
    let rejected = || fail_with(error(ErrorKind::Auth));
    let rejecting = Fake::new("f", [rejected(), rejected()]);
    let providers = providers(&[("groq", &[&rejecting])]);

    let plain = Chain::from_config(&config, "plain", &providers).unwrap();
    let watched = Chain::from_config(&config, "watched", &providers).unwrap();

    assert_eq!((plain.name(), plain.kind()), ("plain", ChainKind::Stt));
    assert_eq!(
        (watched.name(), watched.kind()),
        ("watched", ChainKind::Tts)
    );
    assert_eq!(plain.targets(), [vec![id("groq", 0, "a-model")]]);
    assert_eq!(watched.targets(), [vec![id("groq", 0, "a-voice-model")]]);
    // The rejected key is set aside only where health is on.
    plain.transcribe(stt_request(), &FULL).await.unwrap_err();
    watched.synthesize(tts_request(), &FULL).await.unwrap_err();
    let now = Instant::now();
    assert_eq!(
        plain.state(&id("groq", 0, "a-model"), now),
        State::Available
    );
    assert!(matches!(
        watched.state(&id("groq", 0, "a-voice-model"), now),
        State::CoolingDown { .. }
    ));
}

#[test]
fn a_chain_the_configuration_does_not_name_cannot_be_built() {
    let config = load(TWO_CHAINS, "config.toml").unwrap();
    let providers = providers(&[("groq", &[&Fake::new("f", [])])]);

    let error = Chain::from_config(&config, "missing", &providers).unwrap_err();

    assert_eq!(
        error,
        ChainBuildError::UnknownChain {
            chain: "missing".to_owned()
        }
    );
    assert_eq!(
        error.to_string(),
        "the configuration has no chain named `missing`"
    );
}

#[test]
fn every_chain_of_a_configuration_is_built_under_its_name() {
    let config = load(TWO_CHAINS, "config.toml").unwrap();
    let providers = providers(&[("groq", &[&Fake::new("f", [])])]);

    let chains = build_all(&config, &providers).unwrap();

    let names: Vec<_> = chains.keys().map(String::as_str).collect();
    assert_eq!(names, ["plain", "watched"]);
    for (name, chain) in &chains {
        assert_eq!(chain.name(), name);
    }
    assert_eq!(chains["watched"].kind(), ChainKind::Tts);
    let nothing = load("", "config.toml").unwrap();
    assert!(build_all(&nothing, &providers).unwrap().is_empty());
}

#[test]
fn every_chain_that_cannot_be_built_is_reported() {
    let config = load(TWO_CHAINS, "config.toml").unwrap();
    let stt_only = Provider {
        stt: Some(Fake::new("f", []) as Arc<dyn SttProvider>),
        tts: None,
    };

    // No provider was built at all: both chains fail, in the order of
    // their names.
    let errors = build_all(&config, &Providers::new()).unwrap_err();
    let no_provider = |chain: &str| ChainBuildError::NoProvider {
        chain: chain.to_owned(),
        provider: "groq".to_owned(),
    };
    assert_eq!(errors, [no_provider("plain"), no_provider("watched")]);

    // One chain can be built and the other cannot: the error, and no map.
    let providers = Providers::new().with("groq", Strategy::Ordered, vec![stt_only]);
    let errors = build_all(&config, &providers).unwrap_err();
    assert_eq!(
        errors,
        [ChainBuildError::WrongKind {
            chain: "watched".to_owned(),
            target: id("groq", 0, "a-voice-model"),
            kind: ChainKind::Tts,
        }]
    );
}
