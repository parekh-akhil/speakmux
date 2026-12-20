//! Gemini's prebuilt voices, fixed in code.
//!
//! Both speech models offer the same 30 voices. A voice carries no language:
//! the model finds the language from the text. No request lists the voices,
//! so `serve` calls no provider at start.

use speakmux_core::speech::{ErrorKind, ProviderError, Refusal, Voice};

/// The speech models whose voices are listed here.
const MODELS: [&str; 2] = ["gemini-3.8-flash-tts", "gemini-3.8-flash-lite-tts"];

/// The prebuilt voices, by the names the API takes.
///
/// Read from <https://ai.google.dev/gemini-api/docs/speech-generation> on
/// 2026-12-18.
const VOICES: [&str; 30] = [
    "Zephyr",
    "Puck",
    "Charon",
    "Kore",
    "Fenrir",
    "Leda",
    "Orus",
    "Aoede",
    "Callirrhoe",
    "Autonoe",
    "Enceladus",
    "Iapetus",
    "Umbriel",
    "Algieba",
    "Despina",
    "Erinome",
    "Algenib",
    "Rasalgethi",
    "Laomedeia",
    "Achernar",
    "Alnilam",
    "Schedar",
    "Gacrux",
    "Pulcherrima",
    "Achird",
    "Zubenelgenubi",
    "Sadachbia",
    "Sadaltager",
    "Sulafat",
    "Vindemiatrix",
];

/// The voices of `model`: every voice of [`VOICES`] for each of
/// [`MODELS`], with no language, and none for any other model. The model's
/// name must match exactly.
pub(super) fn of(model: &str) -> Vec<Voice> {
    if !MODELS.contains(&model) {
        return Vec::new();
    }
    VOICES
        .iter()
        .map(|name| Voice {
            id: (*name).to_owned(),
            name: (*name).to_owned(),
            languages: Vec::new(),
        })
        .collect()
}

/// Checks that `voice` is one of the voices of `model`. A model with no
/// voices here takes any voice: its voices are not known.
///
/// # Errors
///
/// Returns an [`ErrorKind::UnsupportedCapability`] refusal with
/// [`Refusal::UnknownVoice`] when `model` is one of [`MODELS`] and `voice`
/// is not one of [`VOICES`], letter case included.
pub(super) fn check(model: &str, voice: &str) -> Result<(), ProviderError> {
    if MODELS.contains(&model) && !VOICES.contains(&voice) {
        return Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::UnknownVoice,
        ));
    }
    Ok(())
}
