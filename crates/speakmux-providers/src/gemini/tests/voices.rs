//! The voice table of Gemini's speech models.

use std::collections::BTreeSet;

use speakmux_core::manifest::{Kind, parse};
use speakmux_core::speech::{TtsProvider, Voice};
use speakmux_core::testkit::silent;

use super::{LITE_SPEECH_MODEL, SPEECH_MODEL, provider};

/// The voices the adapter lists for `model`. Listing them sends nothing.
async fn listed(model: &str) -> Vec<Voice> {
    let server = silent().await;
    let voices = provider(&server).voices(model).await.unwrap();
    assert!(server.last_request().is_none());
    voices
}

#[tokio::test]
async fn both_speech_models_have_the_30_voices_of_googles_page_with_no_language() {
    for model in [SPEECH_MODEL, LITE_SPEECH_MODEL] {
        let voices = listed(model).await;

        let ids: BTreeSet<&str> = voices.iter().map(|voice| voice.id.as_str()).collect();
        assert_eq!(voices.len(), 30, "{model}");
        assert_eq!(ids.len(), 30, "{model}");
        assert_eq!(voices[0].id, "Zephyr");
        assert_eq!(voices[3].id, "Kore");
        assert_eq!(voices[29].id, "Vindemiatrix");
        for voice in &voices {
            assert_eq!(voice.name, voice.id);
            assert!(voice.languages.is_empty(), "{}", voice.id);
        }
    }
}

#[tokio::test]
async fn any_other_model_has_no_voices() {
    for model in [
        "gemini-3.5-transcribe",
        "gemini-3.8-flash",
        "GEMINI-3.8-FLASH-TTS",
        "",
    ] {
        assert!(listed(model).await.is_empty(), "{model}");
    }
}

#[test]
fn the_models_with_voices_are_the_speech_models_of_the_manifest() {
    let manifest = parse(include_str!("../provider.toml")).unwrap();

    let speech: BTreeSet<&str> = manifest
        .models
        .iter()
        .filter(|model| model.kind == Kind::Tts)
        .map(|model| model.id.as_str())
        .collect();

    assert_eq!(speech, BTreeSet::from([SPEECH_MODEL, LITE_SPEECH_MODEL]));
}
