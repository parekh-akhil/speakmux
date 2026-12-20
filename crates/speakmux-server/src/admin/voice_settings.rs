//! `GET /admin/api/voices`: the voice aliases of the configuration, with
//! their display names and a voice for each service, and the language
//! settings. The voices each service lists come from the playground's
//! `GET /voices`; this is what the file says.

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use speakmux_core::config::{AliasTarget, Script, Voices};
use std::collections::BTreeMap;
use utoipa::ToSchema;

use crate::app::AppState;

/// The voice and language settings of the configuration.
#[derive(Debug, Serialize, ToSchema)]
pub struct VoiceSettings {
    /// `enabled` of `[voices]`: whether a voice named like an alias is
    /// replaced by the alias's voice for the service.
    pub enabled: bool,
    /// The aliases, in the order of their names.
    pub aliases: Vec<AliasItem>,
    /// `[language]`.
    pub language: LanguageSettings,
}

/// One voice alias: a name that stands for one voice of each service.
#[derive(Debug, Serialize, ToSchema)]
pub struct AliasItem {
    /// Its name, which requests send as their voice.
    pub name: String,
    /// The name the page shows, when the file gives one.
    pub display_name: Option<String>,
    /// Its voice for each target, a service before its models.
    pub voices: Vec<AliasVoice>,
}

/// The voice of an alias for one target.
#[derive(Debug, Serialize, ToSchema)]
pub struct AliasVoice {
    /// The target as the file writes it: `service` or `service/model`.
    pub target: String,
    /// The voice for any language without one of its own.
    pub voice: String,
    /// The voice for each language the file names, by language code.
    pub languages: BTreeMap<String, String>,
}

/// `[language]` and `[language.scripts]`.
#[derive(Debug, Serialize, ToSchema)]
pub struct LanguageSettings {
    /// Whether the language of a text to speak is found from its script.
    pub detect: bool,
    /// Whether a model that lists its languages is held to them.
    pub enforce: bool,
    /// The least share of letters, in percent, a script needs.
    pub min_share_percent: u8,
    /// Each script detection looks for, with its language, by the script's
    /// name.
    pub scripts: BTreeMap<String, String>,
}

/// The voice aliases and the language settings.
#[utoipa::path(
    get,
    path = "/voices",
    tag = "gateway",
    responses((status = 200, description = "The voice aliases and the language settings", body = VoiceSettings))
)]
pub(crate) async fn voice_settings(State(state): State<AppState>) -> Json<VoiceSettings> {
    let config = state.config();
    let voices = &config.voices;
    let aliases = voices
        .aliases
        .iter()
        .map(|(name, alias)| AliasItem {
            name: name.clone(),
            display_name: voices.display_names.get(name).cloned(),
            voices: alias
                .targets
                .iter()
                .map(|(target, spoken)| voice_of(target, spoken))
                .collect(),
        })
        .collect();
    let language = &config.language;
    Json(VoiceSettings {
        enabled: voices.enabled,
        aliases,
        language: LanguageSettings {
            detect: language.detect,
            enforce: language.enforce,
            min_share_percent: language.min_share_percent,
            scripts: language
                .scripts
                .iter()
                .map(|(script, code): (&Script, &String)| (script.name().to_owned(), code.clone()))
                .collect(),
        },
    })
}

fn voice_of(target: &AliasTarget, spoken: &Voices) -> AliasVoice {
    AliasVoice {
        target: match &target.model {
            Some(model) => format!("{}/{model}", target.provider),
            None => target.provider.clone(),
        },
        voice: spoken.default.clone(),
        languages: spoken
            .languages
            .iter()
            .map(|(code, voice)| (code.to_owned(), voice.clone()))
            .collect(),
    }
}
