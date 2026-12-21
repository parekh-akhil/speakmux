//! The voice tables of both speech models.

use speakmux_core::speech::TtsProvider;
use speakmux_core::testkit::silent;

use super::super::voices::{LANGUAGES, TIMBRE_2_5, TIMBRE_3, of};
use super::provider;

#[test]
fn the_newer_model_has_34_voices_that_speak_every_language() {
    let voices = of(TIMBRE_3);
    assert_eq!(voices.len(), 34);
    assert_eq!(voices[0].id, "Avinash");
    assert!(voices.iter().all(|voice| voice.languages == LANGUAGES));
}

#[test]
fn the_older_model_has_42_voices_each_with_its_best_language() {
    let voices = of(TIMBRE_2_5);
    assert_eq!(voices.len(), 42);
    let gujarati: Vec<&str> = voices
        .iter()
        .filter(|voice| voice.languages == ["gu-IN"])
        .map(|voice| voice.id.as_str())
        .collect();
    assert_eq!(gujarati, ["Falak", "Veera"]);
    let poorvi = voices.iter().find(|voice| voice.id == "Poorvi").unwrap();
    assert_eq!(poorvi.languages, ["hi-en"]);
}

#[test]
fn no_name_is_listed_twice_and_another_model_has_none() {
    for model in [TIMBRE_3, TIMBRE_2_5] {
        let mut ids: Vec<String> = of(model).into_iter().map(|voice| voice.id).collect();
        let count = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), count, "{model}");
    }
    assert!(of("timbre-v9").is_empty());
}

#[tokio::test]
async fn the_list_is_given_without_a_request() {
    let server = silent().await;
    let voices = provider(&server).voices(TIMBRE_3).await.unwrap();
    assert_eq!(voices.len(), 34);
    assert!(server.last_request().is_none());
}
