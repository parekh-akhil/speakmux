//! Direct chains: one one-step chain for each model a provider entry may
//! serve, named `provider/model`, over every key of the entry.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::collections::BTreeMap;
use std::time::Duration;

use routing_fake::{FULL, Fake, error, fail_with, id, ok, providers, stt_request};
use speakmux_core::config::{ChainKind, Strategy, load};
use speakmux_core::manifest;
use speakmux_core::routing::chain::{ChainBuildError, ModelInfo, Providers, build_direct};
use speakmux_core::routing::health::State;
use speakmux_core::routing::limits::Limits;
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

fn model(id: &str, kind: ChainKind) -> ModelInfo {
    ModelInfo {
        id: id.to_owned(),
        kind,
        limits: Limits::default(),
    }
}

fn models(entries: &[(&str, Vec<ModelInfo>)]) -> BTreeMap<String, Vec<ModelInfo>> {
    entries
        .iter()
        .map(|(name, models)| ((*name).to_owned(), models.clone()))
        .collect()
}

const TEXT: &str = r#"
[providers.groq]
credentials = ["env:K1", "env:K2"]
strategy = "round_robin"

[providers.local]
kind = "openai_compatible"
base_url = "http://127.0.0.1:1/v1"
credentials = ["env:K3"]

[server]
direct_deadline_ms = 4000

[chains.listen]
kind = "stt"
deadline_ms = 1000

[[chains.listen.steps]]
targets = ["groq/whisper"]
"#;

#[test]
fn one_direct_chain_per_entry_model_and_side() {
    let config = load(TEXT, "config.toml").unwrap();
    let fakes: Vec<_> = (0..3).map(|_| Fake::new("f", [])).collect();
    let built = providers(&[("groq", &[&fakes[0], &fakes[1]]), ("local", &[&fakes[2]])]);
    let listed = models(&[
        (
            "groq",
            vec![
                model("whisper", ChainKind::Stt),
                model("org/voice", ChainKind::Tts),
            ],
        ),
        (
            "local",
            vec![model("both", ChainKind::Stt), model("both", ChainKind::Tts)],
        ),
    ]);

    let direct = build_direct(&config, &built, &listed).unwrap();

    let names: Vec<_> = direct.keys().map(String::as_str).collect();
    assert_eq!(names, ["groq/org/voice", "groq/whisper", "local/both"]);
    let whisper = &direct["groq/whisper"];
    assert!(whisper.tts.is_none());
    let chain = whisper.get(ChainKind::Stt).unwrap();
    assert_eq!(chain.name(), "groq/whisper");
    assert_eq!(chain.kind(), ChainKind::Stt);
    assert_eq!(chain.deadline(), Duration::from_millis(4000));
    // One step, one target per key of the entry.
    assert_eq!(
        chain.targets(),
        [vec![id("groq", 0, "whisper"), id("groq", 1, "whisper")]]
    );
    let voice = direct["groq/org/voice"].get(ChainKind::Tts).unwrap();
    assert_eq!(voice.kind(), ChainKind::Tts);
    assert!(direct["groq/org/voice"].get(ChainKind::Stt).is_none());
    let both = &direct["local/both"];
    assert_eq!(both.get(ChainKind::Stt).unwrap().kind(), ChainKind::Stt);
    assert_eq!(both.get(ChainKind::Tts).unwrap().kind(), ChainKind::Tts);
    assert_eq!(
        both.get(ChainKind::Tts).unwrap().targets(),
        [vec![id("local", 0, "both")]]
    );
}

/// A chain name has no `/` and a direct chain's name always has one, so the
/// two can never be confused.
#[test]
fn a_direct_chain_never_has_the_name_of_a_configured_chain() {
    let config = load(TEXT, "config.toml").unwrap();
    let fake = Fake::new("f", []);
    let built = providers(&[("groq", &[&fake]), ("local", &[&fake])]);
    let listed = models(&[
        ("groq", vec![model("listen", ChainKind::Stt)]),
        ("local", vec![model("x", ChainKind::Tts)]),
    ]);

    let direct = build_direct(&config, &built, &listed).unwrap();

    for name in config.chains.keys() {
        assert!(!name.contains('/'), "{name}");
        assert!(!direct.contains_key(name), "{name}");
    }
    assert!(direct.keys().all(|name| name.contains('/')));
    assert!(direct.contains_key("groq/listen"));
}

/// The keys of a direct chain are ordered by the entry's strategy, and the
/// gateway's routing sections apply: here `[health]` is on, so a rejected
/// key is set aside, in the direct chain only.
#[tokio::test(start_paused = true)]
async fn a_direct_chain_has_the_entrys_order_and_the_gateways_sections() {
    let config = load(TEXT, "config.toml").unwrap();
    let rejecting = Fake::new("key 1", [fail_with(error(ErrorKind::Auth))]);
    let working = Fake::new("key 2", [ok(), ok()]);
    let built = Providers::new().with(
        "groq",
        Strategy::RoundRobin,
        [&rejecting, &working]
            .into_iter()
            .map(routing_fake::both)
            .collect(),
    );
    let listed = models(&[("groq", vec![model("whisper", ChainKind::Stt)])]);

    let direct = build_direct(&config, &built, &listed).unwrap();
    let chain = direct["groq/whisper"].get(ChainKind::Stt).unwrap();

    let first = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(first.value.text, "key 2");
    assert!(matches!(
        chain.state(&id("groq", 0, "whisper"), Instant::now()),
        State::CoolingDown { .. }
    ));
    let configured =
        speakmux_core::routing::chain::Chain::from_config(&config, "listen", &built).unwrap();
    assert_eq!(
        configured.state(&id("groq", 0, "whisper"), Instant::now()),
        State::Available,
        "a configured chain naming the same target keeps its own health"
    );
}

#[test]
fn an_entry_without_built_providers_is_reported() {
    let config = load(TEXT, "config.toml").unwrap();
    let listed = models(&[("groq", vec![model("whisper", ChainKind::Stt)])]);

    let errors = build_direct(&config, &Providers::new(), &listed).unwrap_err();

    assert_eq!(
        errors,
        [ChainBuildError::NoProvider {
            chain: "groq/whisper".to_owned(),
            provider: "groq".to_owned()
        }]
    );
    let nothing = build_direct(&config, &Providers::new(), &BTreeMap::new()).unwrap();
    assert!(nothing.is_empty());
}

#[test]
fn limits_are_the_fields_of_a_manifest_model() {
    let text = r#"
schema = 1
id = "x"
name = "X"
homepage = "https://example.test"
docs = "https://example.test"
terms = "https://example.test"
auth = "bearer"

[common.capabilities]

[[models]]
id = "m"
kind = "stt"
group = "free"
max_bytes = 25000000
max_clip_seconds = 600
input_formats = ["wav", "mp3"]

[[models]]
id = "v"
kind = "tts"
group = "paid"
max_chars = 200
output_formats = ["wav"]
"#;
    let parsed = manifest::parse(text).unwrap();

    assert_eq!(
        Limits::from(&parsed.models[0]),
        Limits {
            max_bytes: Some(25_000_000),
            max_chars: None,
            max_clip_seconds: Some(600),
            input_formats: vec!["wav".to_owned(), "mp3".to_owned()],
            output_formats: Vec::new(),
            languages: Vec::new(),
            ..Limits::default()
        }
    );
    let speech = Limits::from(&parsed.models[1]);
    assert_eq!(speech.max_chars, Some(200));
    assert_eq!(speech.output_formats, ["wav"]);
    assert_eq!(
        ModelInfo::from(&parsed.models[1]),
        ModelInfo {
            id: "v".to_owned(),
            kind: ChainKind::Tts,
            limits: speech,
        }
    );
}
