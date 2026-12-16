//! The settings of voices and languages in the report of
//! `speakmux check-config`: `[voices]` with its aliases, `[language]` with
//! its scripts, and what a chain sets of its own.
//!
//! Names and voices come from the file and may be a key pasted in the wrong
//! place, so they are printed by the rules that say which text may be
//! repeated ([`is_shown_name`], [`is_shown_model`](speakmux_core::config::is_shown_model),
//! [`is_shown_voice`]) and
//! replaced by a note otherwise. A language code has a fixed form that the
//! file is checked for, so it is printed as written.

use std::collections::BTreeMap;

use speakmux_core::config::{
    AliasTarget, ByLanguage, Config, LanguageConfig, Script, VoiceAlias, Voices, VoicesConfig,
    is_shown_name, is_shown_voice,
};

use super::entry::shown;
use super::section::{Lines, section};

/// What a report prints in place of a name that may be a secret.
pub(super) const HIDDEN_NAME: &str = "(a name not shown because it may be a secret)";

/// What a report prints in place of a voice that may be a secret.
const HIDDEN_VOICE: &str = "(a voice not shown because it may be a secret)";

/// `name` as the report prints it: as written when it may be shown
/// ([`is_shown_name`]), else [`HIDDEN_NAME`].
pub(super) fn shown_name(name: &str) -> &str {
    if is_shown_name(name) {
        name
    } else {
        HIDDEN_NAME
    }
}

/// `voice` as the report prints it: in quotes when it may be shown
/// ([`is_shown_voice`]), else [`HIDDEN_VOICE`].
pub(super) fn shown_voice(voice: &str) -> String {
    if is_shown_voice(voice) {
        format!("\"{voice}\"")
    } else {
        HIDDEN_VOICE.to_owned()
    }
}

/// `[voices]` with its switch and marks, and under it every alias by name,
/// each with, for each target key, its default voice and the voices for
/// languages. An alias is printed whether the section is on or not.
pub(super) fn voices(config: &Config, lines: &mut Lines) {
    let VoicesConfig { enabled, aliases } = &config.voices;
    section("[voices]", [&config.voices; 2], VoicesConfig::fields).print(1, lines);
    if aliases.is_empty() {
        lines.add(2, "aliases (0)");
        return;
    }
    let note = if *enabled {
        ""
    } else {
        "  (disabled: no alias is used)"
    };
    lines.add(2, &format!("aliases ({}):{note}", aliases.len()));
    for (name, alias) in aliases {
        lines.add(3, shown_name(name));
        let VoiceAlias { targets } = alias;
        for (target, voices) in targets {
            lines.add(4, &format!("{}: {}", target_key(target), spoken(voices)));
        }
    }
}

/// The key of an alias as the file writes it: `provider` or
/// `provider/model`.
fn target_key(target: &AliasTarget) -> String {
    let AliasTarget { provider, model } = target;
    match model {
        Some(model) => format!("{provider}/{}", shown(model)),
        None => provider.clone(),
    }
}

/// The voices of one key of an alias: the default one, then those for
/// languages.
fn spoken(voices: &Voices) -> String {
    let Voices { default, languages } = voices;
    let mut parts = vec![format!("default = {}", shown_voice(default))];
    parts.extend(
        languages
            .iter()
            .map(|(code, voice)| format!("{code} = {}", shown_voice(voice))),
    );
    parts.join(", ")
}

/// `[language]` with its switches and marks, and under it each script with
/// its language. The mark of `scripts` is the default table, when the file
/// writes another.
pub(super) fn language(config: &Config, lines: &mut Lines) {
    let LanguageConfig {
        detect: _,
        enforce: _,
        min_share_percent: _,
        scripts,
    } = &config.language;
    section("[language]", [&config.language; 2], LanguageConfig::fields).print(1, lines);
    let default = LanguageConfig::default().scripts;
    let mark = if *scripts == default {
        String::new()
    } else {
        format!("  (default {})", written(&default).join(", "))
    };
    if scripts.is_empty() {
        lines.add(2, &format!("scripts (0){mark}"));
        return;
    }
    lines.add(2, &format!("scripts ({}):{mark}", scripts.len()));
    for each in written(scripts) {
        lines.add(3, &each);
    }
}

/// Each script of `scripts` with its language, as the file writes it.
fn written(scripts: &BTreeMap<Script, String>) -> Vec<String> {
    let each = |(script, code): (&Script, &String)| format!("{script} = \"{code}\"");
    scripts.iter().map(each).collect()
}

/// What a chain of text to speech sets for voices and languages, as far as
/// it sets any: its default voice, its default language and the chain it
/// names for each language.
pub(super) fn chain_settings(
    default_voice: Option<&str>,
    default_language: Option<&str>,
    languages: &ByLanguage<String>,
    lines: &mut Lines,
) {
    if let Some(voice) = default_voice {
        lines.add(2, &format!("default_voice = {}", shown_voice(voice)));
    }
    if let Some(code) = default_language {
        lines.add(2, &format!("default_language = \"{code}\""));
    }
    if languages.is_empty() {
        return;
    }
    lines.add(2, &format!("languages ({}):", languages.len()));
    for (code, chain) in languages.iter() {
        let named = if is_shown_name(chain) {
            format!("\"{chain}\"")
        } else {
            HIDDEN_NAME.to_owned()
        };
        lines.add(3, &format!("{code} = {named}"));
    }
}
