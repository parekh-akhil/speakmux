//! Deepgram's Aura-2 voices, fixed in code.
//!
//! Deepgram names a speech voice inside its model: `aura-2-thalia-en` is the
//! voice `thalia` of Aura-2, speaking English. The gateway's model is
//! `aura-2` and its voice is `thalia-en`; the adapter joins the two. No
//! request lists the voices, so `serve` calls no provider at start.

use speakmux_core::speech::{ErrorKind, ProviderError, Refusal, Voice};

/// The speech model whose voices are listed here.
pub(super) const MODEL: &str = "aura-2";

/// The voices of [`MODEL`]: a name and the language the voice speaks. The
/// voice id is the two joined by `-`, as in `thalia-en`.
///
/// Read from <https://developers.deepgram.com/docs/tts-models> on
/// 2026-12-18: 90 voices, 41 English, 17 Spanish, 9 Dutch, 2 French,
/// 7 German, 9 Italian and 5 Japanese. Deepgram gives each an accent, which
/// the comments keep; a voice carries only its language.
const VOICES: [(&str, &str); 90] = [
    // English (`en`). American (`en-us`) unless noted: amalthea is Filipino (`en-ph`), draco and
    // pandora British (`en-gb`), hyperion and theia Australian (`en-au`).
    ("amalthea", "en"),
    ("andromeda", "en"),
    ("apollo", "en"),
    ("arcas", "en"),
    ("aries", "en"),
    ("asteria", "en"),
    ("athena", "en"),
    ("atlas", "en"),
    ("aurora", "en"),
    ("callista", "en"),
    ("cora", "en"),
    ("cordelia", "en"),
    ("delia", "en"),
    ("draco", "en"),
    ("electra", "en"),
    ("harmonia", "en"),
    ("helena", "en"),
    ("hera", "en"),
    ("hermes", "en"),
    ("hyperion", "en"),
    ("iris", "en"),
    ("janus", "en"),
    ("juno", "en"),
    ("jupiter", "en"),
    ("luna", "en"),
    ("mars", "en"),
    ("minerva", "en"),
    ("neptune", "en"),
    ("odysseus", "en"),
    ("ophelia", "en"),
    ("orion", "en"),
    ("orpheus", "en"),
    ("pandora", "en"),
    ("phoebe", "en"),
    ("pluto", "en"),
    ("saturn", "en"),
    ("selene", "en"),
    ("thalia", "en"),
    ("theia", "en"),
    ("vesta", "en"),
    ("zeus", "en"),
    // Spanish (`es`): Mexican (sirio, estrella, javier, luciano, olivia, valerio), Peninsular
    // (nestor, carina, alvaro, diana, agustina, silvia), Colombian (celeste, gloria), Latin
    // American (aquila, selena) and Argentine (antonia).
    ("sirio", "es"),
    ("nestor", "es"),
    ("carina", "es"),
    ("celeste", "es"),
    ("alvaro", "es"),
    ("diana", "es"),
    ("aquila", "es"),
    ("selena", "es"),
    ("estrella", "es"),
    ("javier", "es"),
    ("agustina", "es"),
    ("antonia", "es"),
    ("gloria", "es"),
    ("luciano", "es"),
    ("olivia", "es"),
    ("silvia", "es"),
    ("valerio", "es"),
    // Dutch (`nl`).
    ("beatrix", "nl"),
    ("daphne", "nl"),
    ("cornelia", "nl"),
    ("sander", "nl"),
    ("hestia", "nl"),
    ("lars", "nl"),
    ("roman", "nl"),
    ("rhea", "nl"),
    ("leda", "nl"),
    // French (`fr`).
    ("agathe", "fr"),
    ("hector", "fr"),
    // German (`de`).
    ("elara", "de"),
    ("aurelia", "de"),
    ("lara", "de"),
    ("julius", "de"),
    ("fabian", "de"),
    ("kara", "de"),
    ("viktoria", "de"),
    // Italian (`it`).
    ("melia", "it"),
    ("elio", "it"),
    ("flavio", "it"),
    ("maia", "it"),
    ("cinzia", "it"),
    ("cesare", "it"),
    ("livia", "it"),
    ("dionisio", "it"),
    ("demetra", "it"),
    // Japanese (`ja`).
    ("uzume", "ja"),
    ("ebisu", "ja"),
    ("fujin", "ja"),
    ("izanami", "ja"),
    ("ama", "ja"),
];

/// The voices of `model`: every voice of [`VOICES`] for [`MODEL`], and none
/// for any other model. The model's name must match exactly.
pub(super) fn of(model: &str) -> Vec<Voice> {
    if model != MODEL {
        return Vec::new();
    }
    VOICES
        .iter()
        .map(|(name, language)| Voice {
            id: format!("{name}-{language}"),
            name: shown(name),
            languages: vec![(*language).to_owned()],
        })
        .collect()
}

/// Checks that `voice` is one of the voices of `model`. A model with no
/// voices here takes any voice: its voices are not known.
///
/// # Errors
///
/// Returns an [`ErrorKind::UnsupportedCapability`] refusal with
/// [`Refusal::UnknownVoice`] when `model` is [`MODEL`] and `voice` is not
/// one of its voices, letter case included.
pub(super) fn check(model: &str, voice: &str) -> Result<(), ProviderError> {
    let listed = VOICES
        .iter()
        .any(|(name, language)| voice.split_once('-') == Some((*name, *language)));
    if model == MODEL && !listed {
        return Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::UnknownVoice,
        ));
    }
    Ok(())
}

/// A voice's name as it is shown: its first letter in upper case.
fn shown(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}
