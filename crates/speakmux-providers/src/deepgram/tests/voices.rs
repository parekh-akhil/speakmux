//! The voice table of Aura-2.

use std::collections::{BTreeMap, BTreeSet};

use speakmux_core::manifest::{Kind, parse};
use speakmux_core::speech::{TtsProvider, Voice};
use speakmux_core::testkit::silent;

use super::provider;

/// The voices the adapter lists for `model`. Listing them sends nothing.
async fn listed(model: &str) -> Vec<Voice> {
    let server = silent().await;
    let voices = provider(&server).voices(model).await.unwrap();
    assert!(server.last_request().is_none());
    voices
}

/// The languages the manifest gives `aura-2`.
fn manifest_languages() -> BTreeSet<String> {
    let manifest = parse(include_str!("../provider.toml")).unwrap();
    let model = manifest
        .models
        .iter()
        .find(|model| model.id == "aura-2" && model.kind == Kind::Tts)
        .unwrap();
    model.languages.iter().cloned().collect()
}

#[tokio::test]
async fn aura_2_has_the_90_voices_of_deepgrams_page_in_seven_languages() {
    let voices = listed("aura-2").await;

    let mut per_language = BTreeMap::new();
    for voice in &voices {
        *per_language.entry(voice.languages[0].as_str()).or_insert(0) += 1;
    }
    assert_eq!(voices.len(), 90);
    assert_eq!(
        per_language,
        BTreeMap::from([
            ("de", 7),
            ("en", 41),
            ("es", 17),
            ("fr", 2),
            ("it", 9),
            ("ja", 5),
            ("nl", 9),
        ])
    );
}

#[tokio::test]
async fn every_id_is_unique_and_ends_in_its_language_which_the_model_lists() {
    let languages = manifest_languages();
    let voices = listed("aura-2").await;

    let ids: BTreeSet<&str> = voices.iter().map(|voice| voice.id.as_str()).collect();
    assert_eq!(ids.len(), voices.len());
    for voice in &voices {
        let [language] = &voice.languages[..] else {
            panic!("{} has not one language", voice.id);
        };
        assert!(voice.id.ends_with(&format!("-{language}")), "{}", voice.id);
        assert!(languages.contains(language), "{}", voice.id);
    }
    let spoken: BTreeSet<String> = voices
        .iter()
        .map(|voice| voice.languages[0].clone())
        .collect();
    assert_eq!(spoken, languages);
}

#[tokio::test]
async fn a_voice_has_its_id_its_name_and_its_language() {
    let voices = listed("aura-2").await;

    let thalia = voices.iter().find(|voice| voice.id == "thalia-en").unwrap();
    assert_eq!(thalia.name, "Thalia");
    assert_eq!(thalia.languages, ["en"]);
    let sirio = voices.iter().find(|voice| voice.id == "sirio-es").unwrap();
    assert_eq!(sirio.name, "Sirio");
}

#[tokio::test]
async fn any_other_model_has_no_voices() {
    for model in ["aura", "aura-2-thalia-en", "Aura-2", "nova-3", ""] {
        assert!(listed(model).await.is_empty(), "{model}");
    }
}
