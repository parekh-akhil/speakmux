//! Gnani's Timbre voices, fixed in code.
//!
//! No request lists the voices, so `serve` calls no provider at start. A
//! voice name goes to Gnani as it is written here: Gnani matches it letter
//! case included, and answers a voice of the other model with 400.

use speakmux_core::speech::{ErrorKind, ProviderError, Refusal, Voice};

/// The newer speech model: every voice speaks every language.
pub(super) const TIMBRE_3: &str = "timbre-v3.0";

/// The older speech model: each voice has a language it speaks best.
pub(super) const TIMBRE_2_5: &str = "timbre-v2.5";

/// The model that speaks with a voice made from a recording, and only with
/// one (`clone.rs`).
pub(super) const CLONED: &str = "vachana-vc-v1";

/// The ten languages of both speech models, as Gnani names them.
pub(super) const LANGUAGES: [&str; 10] = [
    "bn-IN", "en-IN", "gu-IN", "hi-IN", "kn-IN", "ml-IN", "mr-IN", "pa-IN", "ta-IN", "te-IN",
];

/// The 34 voices of [`TIMBRE_3`], as Gnani's speech page names them, read on
/// 2026-12-21 (<https://docs.gnani.ai/api/TTS/tts-inference>). Gnani's
/// changelog of 2026-10-14 also says 34; its voices page lists only the first
/// 13, with genders: Avinash, Shubham, Prakash, Devansh, Yashraj and Harshad
/// are male, Shivani, Lakshmi, Kalpana, Chetana, Vasudha, Riyaa and Tarika
/// female. The live run of 2026-12-21 spoke with each.
const TIMBRE_3_VOICES: [&str; 34] = [
    "Avinash",
    "Shivani",
    "Lakshmi",
    "Kalpana",
    "Shubham",
    "Prakash",
    "Devansh",
    "Yashraj",
    "Chetana",
    "Vasudha",
    "Harshad",
    "Riyaa",
    "Tarika",
    "Anitasingh",
    "Lakshmidevi",
    "Priyasharm",
    "Rahulmehta",
    "Vikramdasu",
    "Sohini",
    "Arko",
    "Sunaina",
    "Rajeev",
    "Rajni",
    "Mahendra",
    "Neelam",
    "Rakesh",
    "Shruthi",
    "Manjunath",
    "Rekha",
    "Vinod",
    "Santosh",
    "Sneha",
    "Nitin",
    "Swathi",
];

/// The 42 voices of [`TIMBRE_2_5`], each with the language it speaks best,
/// from <https://docs.gnani.ai/api/TTS/available-voices>, read on
/// 2026-12-21. Another language works, at lower quality. Poorvi speaks
/// Hinglish, `hi-en`. The gender of each follows in its comment.
const TIMBRE_2_5_VOICES: [(&str, &str); 42] = [
    ("Ambuja", "hi-IN"),  // female
    ("Asmita", "ta-IN"),  // female
    ("Bhavna", "hi-IN"),  // female
    ("Brinda", "ta-IN"),  // female
    ("Chitra", "hi-IN"),  // female
    ("Deepak", "hi-IN"),  // male
    ("Devika", "en-IN"),  // female
    ("Dhruva", "bn-IN"),  // male
    ("Falak", "gu-IN"),   // female
    ("Girish", "en-IN"),  // male
    ("Hemraj", "hi-IN"),  // male
    ("Ishaan", "mr-IN"),  // male
    ("Jalaj", "hi-IN"),   // male
    ("Jwala", "hi-IN"),   // female
    ("Kaveri", "en-IN"),  // female
    ("Kavin", "kn-IN"),   // male
    ("Kirra", "bn-IN"),   // female
    ("Lavanya", "te-IN"), // female
    ("Lehara", "te-IN"),  // female
    ("Mehuli", "pa-IN"),  // female
    ("Nalini", "hi-IN"),  // female
    ("Noopur", "ta-IN"),  // female
    ("Omkar", "hi-IN"),   // male
    ("Poorvi", "hi-en"),  // female
    ("Pranav", "en-IN"),  // male
    ("Reshma", "ml-IN"),  // female
    ("Riyaan", "ml-IN"),  // male
    ("Roopesh", "hi-IN"), // male
    ("Saanvi", "kn-IN"),  // female
    ("Shlok", "en-IN"),   // male
    ("Suhana", "te-IN"),  // female
    ("Trisha", "ta-IN"),  // female
    ("Trupti", "en-IN"),  // female
    ("Urmila", "hi-IN"),  // female
    ("Varuni", "te-IN"),  // female
    ("Vedika", "ta-IN"),  // female
    ("Veera", "gu-IN"),   // male
    ("Vikrant", "hi-IN"), // male
    ("Yashvi", "hi-IN"),  // female
    ("Yukti", "te-IN"),   // female
    ("Zahira", "mr-IN"),  // female
    ("Zayan", "pa-IN"),   // male
];

/// The voices of `model`: the voices of [`TIMBRE_3`], each with all ten
/// languages, those of [`TIMBRE_2_5`], each with the language it speaks
/// best, and none for any other model. The model's name must match exactly.
pub(super) fn of(model: &str) -> Vec<Voice> {
    match model {
        TIMBRE_3 => TIMBRE_3_VOICES
            .iter()
            .map(|name| Voice {
                id: (*name).to_owned(),
                name: (*name).to_owned(),
                languages: LANGUAGES.iter().map(|code| (*code).to_owned()).collect(),
            })
            .collect(),
        TIMBRE_2_5 => TIMBRE_2_5_VOICES
            .iter()
            .map(|(name, language)| Voice {
                id: (*name).to_owned(),
                name: (*name).to_owned(),
                languages: vec![(*language).to_owned()],
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Checks that `voice` is one of the voices of `model`. A model with no
/// voices here takes any voice: its voices are not known.
///
/// # Errors
///
/// Returns an [`ErrorKind::UnsupportedCapability`] refusal with
/// [`Refusal::UnknownVoice`] when `model` is one of the two speech models
/// and `voice` is not one of its voices, letter case included.
pub(super) fn check(model: &str, voice: &str) -> Result<(), ProviderError> {
    let listed = match model {
        TIMBRE_3 => TIMBRE_3_VOICES.contains(&voice),
        TIMBRE_2_5 => TIMBRE_2_5_VOICES.iter().any(|(name, _)| *name == voice),
        _ => true,
    };
    if listed {
        Ok(())
    } else {
        Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::UnknownVoice,
        ))
    }
}
