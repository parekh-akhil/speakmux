//! The warnings at the start about voice aliases: a voice an alias names for
//! a target that the provider does not list for its model.

use std::collections::{BTreeMap, BTreeSet};

use speakmux_core::config::{ChainKind, Config, TargetRef, Voices, is_shown_name, is_shown_voice};
use speakmux_core::routing::chain::{Chain, Direct};

use crate::headers::shown_model;

/// What a warning writes for a name that may not be shown.
const HIDDEN_NAME: &str = "(a name not shown because it may be a secret)";

/// What a warning writes for a voice that may not be shown.
const HIDDEN_VOICE: &str = "(a voice not shown because it may be a secret)";

/// One warning for each voice of an alias that is not in the list the
/// provider gave for a target, for each target of a chain of text to speech
/// or of a model named directly. A voice is the alias's default one or one
/// for a language, and is named once for each alias and target. A target
/// whose list is empty, because the provider names none or could not be
/// asked, is not checked, and no alias is while `[voices]` is off.
///
/// A name or a voice that may be a secret is not written
/// ([`is_shown_name`], [`is_shown_voice`]).
pub(super) fn unlisted(
    config: &Config,
    chains: &BTreeMap<String, Chain>,
    direct: &BTreeMap<String, Direct>,
) -> Vec<String> {
    if !config.voices.enabled {
        return Vec::new();
    }
    let direct = direct.values().filter_map(|held| held.tts.as_ref());
    let mut found = BTreeSet::new();
    for chain in chains.values().chain(direct) {
        if chain.kind() != ChainKind::Tts {
            continue;
        }
        for (key, listed) in chain
            .voices()
            .into_iter()
            .filter(|(_, list)| !list.is_empty())
        {
            let target = TargetRef {
                provider: key.provider.clone(),
                model: key.model.clone(),
            };
            for (name, alias) in &config.voices.aliases {
                let Some(voices) = alias.voices_for(&target) else {
                    continue;
                };
                for voice in named(voices) {
                    if !listed.iter().any(|offered| offered.id == voice) {
                        found.insert((name, key.provider.as_str(), key.model.as_str(), voice));
                    }
                }
            }
        }
    }
    found.into_iter().map(line).collect()
}

/// The voices of `voices`, the default one and those for languages.
fn named(voices: &Voices) -> Vec<&str> {
    let for_languages = voices.languages.iter().map(|(_, voice)| voice.as_str());
    std::iter::once(voices.default.as_str())
        .chain(for_languages)
        .collect()
}

/// The warning on `voice` of the alias `alias` for the target
/// `provider/model`.
fn line((alias, provider, model, voice): (&String, &str, &str, &str)) -> String {
    let alias = if is_shown_name(alias) {
        format!("`{alias}`")
    } else {
        HIDDEN_NAME.to_owned()
    };
    let voice = if is_shown_voice(voice) {
        format!("`{voice}`")
    } else {
        HIDDEN_VOICE.to_owned()
    };
    format!(
        "the voice alias {alias} has the voice {voice} for the target `{provider}/{}`, which the \
         provider does not list for that model: the target will refuse a request that is asked \
         for it",
        shown_model(model)
    )
}
