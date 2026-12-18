//! The warnings at the start about voice aliases: a voice an alias names for
//! a target that the provider does not list for its model.

use std::collections::{BTreeMap, BTreeSet};

use speakmux_core::config::{
    ChainKind, Config, HIDDEN_NAME, HIDDEN_VOICE, TargetRef, VoiceAlias, Voices, is_shown_name,
    is_shown_voice,
};
use speakmux_core::routing::chain::{Chain, Direct};
use speakmux_core::speech::Voice;

use crate::headers::shown_model;

/// One voice of an alias that a target lacks: the alias, the provider entry,
/// the model and the voice.
type Unlisted<'a> = (&'a str, &'a str, &'a str, &'a str);

/// Which keys of an alias are checked against a target.
#[derive(Clone, Copy)]
enum Keys {
    /// The key of the target's model, else that of its provider entry
    /// ([`VoiceAlias::voices_for`]): the voices a chain asks for.
    Routed,
    /// Only a key that names the model. A key of the provider entry is meant
    /// for the models its chains use, and is not held against every model
    /// that a request may name directly.
    Model,
}

/// One warning for each voice of an alias that is not in the list the
/// provider gave for a target, for each target of a chain of text to speech
/// and of a model named directly. A voice is the alias's default one or one
/// for a language, and is named once for each alias and target, however
/// many chains, credentials or steps hold the target.
///
/// For a target of a chain the alias's voices are those of the key of its
/// model, else of the key of its provider entry. For a model named directly
/// only a key that names that model is checked
/// ([`VoiceAlias::voices_of_model`]). A target
/// whose list is empty, because the provider names none or could not be
/// asked, is not checked, and no alias is while `[voices]` is off.
///
/// The provider entry is written as the file names it. An alias name or a
/// voice that may be a secret is not written ([`is_shown_name`],
/// [`is_shown_voice`]).
pub(super) fn unlisted(
    config: &Config,
    chains: &BTreeMap<String, Chain>,
    direct: &BTreeMap<String, Direct>,
) -> Vec<String> {
    if !config.voices.enabled {
        return Vec::new();
    }
    let routed = chains.values().map(|chain| (chain, Keys::Routed));
    let named = direct.values().filter_map(|held| held.tts.as_ref());
    let all = routed.chain(named.map(|chain| (chain, Keys::Model)));
    let mut found = BTreeSet::new();
    for (chain, keys) in all.filter(|(chain, _)| chain.kind() == ChainKind::Tts) {
        for (key, listed) in chain.voices() {
            let target = TargetRef {
                provider: key.provider.clone(),
                model: key.model.clone(),
            };
            for (name, alias) in &config.voices.aliases {
                let lacking = lacking(alias, &target, keys, listed);
                let each = lacking.map(|voice| (name.as_str(), &*key.provider, &*key.model, voice));
                found.extend(each);
            }
        }
    }
    found.into_iter().map(line).collect()
}

/// The voices `alias` has for `target`, by the keys `keys`, that `listed`
/// lacks. None when the list is empty or the alias has no voice for the
/// target.
fn lacking<'a>(
    alias: &'a VoiceAlias,
    target: &TargetRef,
    keys: Keys,
    listed: &'a [Voice],
) -> impl Iterator<Item = &'a str> {
    let voices = match keys {
        Keys::Routed => alias.voices_for(target),
        Keys::Model => alias.voices_of_model(target),
    };
    let named = voices
        .filter(|_| !listed.is_empty())
        .map(named)
        .unwrap_or_default();
    named
        .into_iter()
        .filter(move |voice| !listed.iter().any(|offered| offered.id == *voice))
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
fn line((alias, provider, model, voice): Unlisted<'_>) -> String {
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
