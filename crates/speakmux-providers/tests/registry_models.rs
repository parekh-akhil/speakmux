//! The models a provider entry may serve directly, from its kind's manifest
//! or from its `models`, and the direct chains built over them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::{ChainKind, Config, ProviderEntry, load};
use speakmux_core::routing::chain::{ModelInfo, build_direct};
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::target::TargetId;
use speakmux_providers::registry::{RegistryErrorKind, manifest, models, targets};

fn config(text: &str) -> Config {
    load(text, "config.toml").unwrap()
}

fn entry(text: &str, name: &str) -> ProviderEntry {
    config(text).providers[name].clone()
}

fn ids(models: &[ModelInfo]) -> Vec<(&str, ChainKind)> {
    models
        .iter()
        .map(|model| (model.id.as_str(), model.kind))
        .collect()
}

const GROQ: &str = "[providers.groq]\ncredentials = [\"env:K1\", \"env:K2\"]\n";

const LOCAL: &str = "[providers.local]\nkind = \"openai_compatible\"\n\
                     base_url = \"http://127.0.0.1:1/v1\"\ncredentials = [\"env:K3\"]\n";

#[test]
fn each_kind_has_its_manifest() {
    assert_eq!(manifest("groq").unwrap().id, "groq");
    assert_eq!(
        manifest("openai_compatible").unwrap().id,
        "openai_compatible"
    );
    assert!(manifest("mystery").is_none());
}

#[test]
fn groqs_models_come_from_its_manifest_with_their_limits() {
    let served = models(&entry(GROQ, "groq")).unwrap();

    assert_eq!(
        ids(&served),
        [
            ("whisper-large-v3", ChainKind::Stt),
            ("whisper-large-v3-turbo", ChainKind::Stt),
            ("canopylabs/orpheus-v1-english", ChainKind::Tts),
            ("canopylabs/orpheus-arabic-saudi", ChainKind::Tts),
        ]
    );
    let whisper = &served[0].limits;
    assert_eq!(whisper.max_bytes, Some(25_000_000));
    assert!(whisper.input_formats.contains(&"wav".to_owned()));
    let orpheus = &served[2].limits;
    assert_eq!(orpheus.max_chars, Some(200));
    assert_eq!(orpheus.output_formats, ["wav"]);
}

/// `models` on an entry of a kind that lists its models keeps only those,
/// in the order `models` writes them.
#[test]
fn models_restrict_the_manifests_list() {
    let text =
        format!("{GROQ}models = [\"canopylabs/orpheus-v1-english\", \"whisper-large-v3-turbo\"]\n");

    let served = models(&entry(&text, "groq")).unwrap();

    assert_eq!(
        ids(&served),
        [
            ("canopylabs/orpheus-v1-english", ChainKind::Tts),
            ("whisper-large-v3-turbo", ChainKind::Stt),
        ]
    );
    assert_eq!(served[0].limits.max_chars, Some(200));
}

/// A model listed in neither the manifest nor `models` is not served; one
/// in `models` and not in the manifest is an error at its place in the list.
#[test]
fn a_model_the_manifest_does_not_list_is_an_error() {
    let text = format!("{GROQ}models = [\"not-groqs\", \"whisper-large-v3\", \"nor-this\"]\n");

    let errors = models(&entry(&text, "groq")).unwrap_err();

    let found: Vec<_> = errors
        .errors()
        .iter()
        .map(|error| (error.kind(), error.model()))
        .collect();
    assert_eq!(
        found,
        [
            (RegistryErrorKind::UnknownModel, Some(0)),
            (RegistryErrorKind::UnknownModel, Some(2)),
        ]
    );
    let message = errors.errors()[0].message();
    assert!(message.contains("`not-groqs`"), "{message}");
    assert!(message.contains("`groq`"), "{message}");
    let all = models(&entry(GROQ, "groq")).unwrap();
    assert!(all.iter().all(|model| model.id != "not-groqs"));
}

/// The `openai_compatible` manifest lists no models of its own: an entry
/// serves what its `models` names, on every side the kind serves, with no
/// limits, and nothing without `models`.
#[test]
fn an_openai_compatible_entrys_models_come_from_its_models() {
    let text = format!("{LOCAL}models = [\"whisper-small\", \"org/piper\"]\n");

    let served = models(&entry(&text, "local")).unwrap();

    assert_eq!(
        ids(&served),
        [
            ("whisper-small", ChainKind::Stt),
            ("whisper-small", ChainKind::Tts),
            ("org/piper", ChainKind::Stt),
            ("org/piper", ChainKind::Tts),
        ]
    );
    assert!(served.iter().all(|model| model.limits == Limits::default()));
    assert!(models(&entry(LOCAL, "local")).unwrap().is_empty());
}

#[test]
fn an_unknown_kind_has_no_models() {
    let text = "[providers.mystery]\ncredentials = [\"env:K\"]\n";

    let errors = models(&entry(text, "mystery")).unwrap_err();

    assert_eq!(errors.errors().len(), 1);
    assert_eq!(errors.errors()[0].kind(), RegistryErrorKind::UnknownKind);
    assert_eq!(errors.errors()[0].model(), None);
}

/// From a configuration to its direct chains: one per entry, model and
/// side, each over every key of the entry.
#[test]
fn the_direct_chains_of_a_configuration() {
    let config = config(&format!(
        "{GROQ}models = [\"whisper-large-v3\"]\n{LOCAL}models = [\"m\"]\n"
    ));
    let env: BTreeMap<String, String> = ["K1", "K2", "K3"]
        .into_iter()
        .map(|name| (name.to_owned(), "zq-key".to_owned()))
        .collect();
    let built = targets(&config, &env).unwrap().providers();
    let listed: BTreeMap<String, Vec<ModelInfo>> = config
        .providers
        .iter()
        .map(|(name, entry)| (name.clone(), models(entry).unwrap()))
        .collect();

    let direct = build_direct(&config, &built, &listed).unwrap();

    let names: Vec<_> = direct.keys().map(String::as_str).collect();
    assert_eq!(names, ["groq/whisper-large-v3", "local/m"]);
    let whisper = direct["groq/whisper-large-v3"].get(ChainKind::Stt).unwrap();
    let key = |credential| TargetId {
        provider: "groq".to_owned(),
        credential,
        model: "whisper-large-v3".to_owned(),
    };
    assert_eq!(whisper.targets(), [vec![key(0), key(1)]]);
    assert!(direct["groq/whisper-large-v3"].tts.is_none());
    assert!(direct["local/m"].stt.is_some() && direct["local/m"].tts.is_some());
    assert_eq!(whisper.deadline(), config.server.direct_deadline());
}
