//! The models a provider entry may serve directly, from its kind's manifest
//! or from its `models`, and the direct chains built over them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::{ChainKind, Config, ProviderEntry, load};
use speakmux_core::routing::chain::{ModelInfo, build_direct};
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::target::TargetId;
use speakmux_providers::registry::{
    RegistryErrorKind, direct_models, lists, manifest, models, targets,
};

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

/// The list of a side keeps only the models it names on that side, in its
/// order; a side without a list serves every model of that side, and an
/// empty list none.
#[test]
fn each_sides_list_restricts_that_side_only() {
    let text = format!("{GROQ}stt_models = [\"whisper-large-v3-turbo\"]\n");

    let served = models(&entry(&text, "groq")).unwrap();

    assert_eq!(
        ids(&served),
        [
            ("whisper-large-v3-turbo", ChainKind::Stt),
            ("canopylabs/orpheus-v1-english", ChainKind::Tts),
            ("canopylabs/orpheus-arabic-saudi", ChainKind::Tts),
        ]
    );
    let text = format!(
        "{GROQ}stt_models = []\ntts_models = [\"canopylabs/orpheus-arabic-saudi\", \
         \"canopylabs/orpheus-v1-english\"]\n"
    );
    let served = models(&entry(&text, "groq")).unwrap();
    assert_eq!(
        ids(&served),
        [
            ("canopylabs/orpheus-arabic-saudi", ChainKind::Tts),
            ("canopylabs/orpheus-v1-english", ChainKind::Tts),
        ]
    );
    assert_eq!(served[1].limits.max_chars, Some(200));
}

/// A name the manifest does not list for the side of its list is an error
/// at its place in that list, also when the manifest lists it for the
/// other side.
#[test]
fn a_model_the_manifest_does_not_list_for_its_side_is_an_error() {
    let text = format!(
        "{GROQ}stt_models = [\"not-groqs\", \"whisper-large-v3\", \
         \"canopylabs/orpheus-v1-english\"]\ntts_models = [\"whisper-large-v3\"]\n"
    );

    let errors = models(&entry(&text, "groq")).unwrap_err();

    let found: Vec<_> = errors
        .errors()
        .iter()
        .map(|error| (error.kind(), error.model()))
        .collect();
    assert_eq!(
        found,
        [
            (RegistryErrorKind::UnknownModel, Some((ChainKind::Stt, 0))),
            (RegistryErrorKind::UnknownModel, Some((ChainKind::Stt, 2))),
            (RegistryErrorKind::UnknownModel, Some((ChainKind::Tts, 0))),
        ]
    );
    let message = errors.errors()[0].message();
    assert!(message.contains("`not-groqs` in `stt_models`"), "{message}");
    assert!(message.contains("`groq`"), "{message}");
    assert!(message.contains("`whisper-large-v3-turbo`"), "{message}");
    assert!(!message.contains("orpheus"), "{message}");
    let message = errors.errors()[2].message();
    assert!(
        message.contains("is not a text-to-speech model"),
        "{message}"
    );
}

/// A model that is not an ordinary name in each part may be a key pasted
/// into the list: it is not repeated.
#[test]
fn a_model_that_may_be_a_secret_is_not_repeated() {
    let key = "gsk_Zq81kLmNoPqRsTuVwXyZ0123456789abcdef";
    let text = format!("{GROQ}stt_models = [\"{key}\"]\n");

    let errors = models(&entry(&text, "groq")).unwrap_err();

    let message = errors.errors()[0].message();
    assert!(
        !message.contains(key) && !message.contains("gsk_"),
        "{message}"
    );
    assert!(
        message.contains("not shown because it may be a secret"),
        "{message}"
    );
}

/// The `openai_compatible` manifest lists no models of its own: an entry
/// serves on each side what the list of that side names, with no limits,
/// and nothing on a side without a list.
#[test]
fn an_openai_compatible_entry_serves_each_side_its_list() {
    let text = format!(
        "{LOCAL}stt_models = [\"whisper-small\"]\ntts_models = [\"org/piper\", \"whisper-small\"]\n"
    );

    let served = models(&entry(&text, "local")).unwrap();

    assert_eq!(
        ids(&served),
        [
            ("whisper-small", ChainKind::Stt),
            ("org/piper", ChainKind::Tts),
            ("whisper-small", ChainKind::Tts),
        ]
    );
    assert!(served.iter().all(|model| model.limits == Limits::default()));
    assert!(models(&entry(LOCAL, "local")).unwrap().is_empty());
    let listening = format!("{LOCAL}stt_models = [\"whisper-small\"]\n");
    assert_eq!(
        ids(&models(&entry(&listening, "local")).unwrap()),
        [("whisper-small", ChainKind::Stt)]
    );
}

#[test]
fn an_unknown_kind_has_no_models() {
    let text = "[providers.mystery]\ncredentials = [\"env:K\"]\n";

    let errors = models(&entry(text, "mystery")).unwrap_err();

    assert_eq!(errors.errors().len(), 1);
    assert_eq!(errors.errors()[0].kind(), RegistryErrorKind::UnknownKind);
    assert_eq!(errors.errors()[0].model(), None);
}

/// The models of every entry of a configuration, by entry name; or every
/// error of every entry, each naming its entry.
#[test]
fn the_direct_models_of_a_configuration_are_those_of_each_entry() {
    let text = format!("{GROQ}tts_models = []\n{LOCAL}tts_models = [\"m\"]\n");

    let listed = direct_models(&config(&text)).unwrap();

    let names: Vec<_> = listed.keys().map(String::as_str).collect();
    assert_eq!(names, ["groq", "local"]);
    assert_eq!(listed["groq"], models(&entry(&text, "groq")).unwrap());
    assert_eq!(ids(&listed["local"]), [("m", ChainKind::Tts)]);

    let refused = format!(
        "{GROQ}stt_models = [\"nope\"]\n{LOCAL}\n[providers.mystery]\ncredentials = [\"env:K\"]\n"
    );
    let errors = direct_models(&config(&refused)).unwrap_err();
    let found: Vec<_> = errors
        .errors()
        .iter()
        .map(|error| (error.entry(), error.kind()))
        .collect();
    assert_eq!(
        found,
        [
            (Some("groq"), RegistryErrorKind::UnknownModel),
            (Some("mystery"), RegistryErrorKind::UnknownKind),
        ]
    );
    assert!(
        errors
            .to_string()
            .starts_with("provider `groq`: model `nope`")
    );
}

/// From a configuration to its direct chains: one per entry, model and
/// side, each over every key of the entry.
#[test]
fn the_direct_chains_of_a_configuration() {
    let config = config(&format!(
        "{GROQ}stt_models = [\"whisper-large-v3\"]\ntts_models = []\n\
         {LOCAL}stt_models = [\"m\"]\ntts_models = [\"m\"]\n"
    ));
    let env: BTreeMap<String, String> = ["K1", "K2", "K3"]
        .into_iter()
        .map(|name| (name.to_owned(), "zq-key".to_owned()))
        .collect();
    let built = targets(&config, &env).unwrap().providers();
    let listed = direct_models(&config).unwrap();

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

/// Whether a manifest lists a model is asked for one side; a kind that
/// lists no models, and one no adapter has, say nothing of any model.
#[test]
fn a_manifest_says_whether_it_lists_a_model_for_a_side() {
    let groq = |side, model| lists("groq", side, model);

    assert_eq!(groq(ChainKind::Stt, "whisper-large-v3"), Some(true));
    assert_eq!(groq(ChainKind::Tts, "whisper-large-v3"), Some(false));
    assert_eq!(groq(ChainKind::Stt, "whisper"), Some(false));
    for kind in ["openai_compatible", "no-such-kind"] {
        assert_eq!(lists(kind, ChainKind::Stt, "whisper"), None);
    }
}
