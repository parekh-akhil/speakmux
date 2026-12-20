//! The warnings of voices and languages in the report of
//! `speakmux check-config`: what is valid and may still be a mistake. None
//! of them stops the file from being valid.
//!
//! A chain with no `default_voice` beside one that has, or the other way
//! round, is allowed and is not warned of. No warning is made of a model
//! whose manifest lists no languages: such a model accepts every language.
//!
//! A chain is named as written, as everywhere in the report; an alias name
//! and a model only when they may be shown.

use std::collections::BTreeSet;

use speakmux_core::config::{ChainConfig, Config, TargetRef, same_language};
use speakmux_core::routing::chain::ModelInfo;
use speakmux_providers::registry;

use super::entry::shown;
use super::voices::quoted_name;

/// The warnings on the voices and languages of the chains of `config`, for
/// each chain by name: its default voice, then the chains it names for
/// languages, then its default language.
pub(super) fn voices_and_languages(config: &Config) -> Vec<String> {
    let mut warnings = Vec::new();
    for (name, chain) in &config.chains {
        warnings.extend(default_voice(name, chain, config));
        if config.language.enforce {
            warnings.extend(named_chains(name, chain, config));
            warnings.extend(default_language(name, chain, config));
        }
    }
    warnings
}

/// One warning for each target that the alias `chain` has as its
/// `default_voice` has no voice for. The targets are those of `chain` and of
/// the chains of its `languages` that have no default voice of their own,
/// which then speak with this one. None when `default_voice` is no alias.
/// With `[voices]` off, one warning that the alias name is sent to the
/// providers as it is written.
fn default_voice(name: &str, chain: &ChainConfig, config: &Config) -> Vec<String> {
    let Some(voice) = chain.default_voice.as_deref() else {
        return Vec::new();
    };
    let Some(alias) = config.voices.aliases.get(voice) else {
        return Vec::new();
    };
    if !config.voices.enabled {
        return vec![aliases_off(name, voice)];
    }
    let reached = chain
        .languages
        .iter()
        .filter_map(|(_, other)| Some((other, config.chains.get(other)?)))
        .filter(|(_, other)| other.default_voice.is_none());
    let mut seen = BTreeSet::new();
    let mut warnings = Vec::new();
    let own = std::iter::once((None, chain));
    let all = own.chain(reached.map(|(other, chain)| (Some(other), chain)));
    for (via, held) in all {
        for target in held.steps.iter().flat_map(|step| &step.targets) {
            if seen.insert((&target.provider, &target.model)) && alias.voices_for(target).is_none()
            {
                warnings.push(no_voice(name, voice, target, via));
            }
        }
    }
    warnings
}

fn aliases_off(chain: &str, voice: &str) -> String {
    format!(
        "Warning: chain `{chain}`: its `default_voice` is the voice alias {}, but `[voices]` is \
         off: a request with no `voice` sends that name to the providers as a voice.",
        quoted_name(voice)
    )
}

fn no_voice(chain: &str, voice: &str, target: &TargetRef, via: Option<&String>) -> String {
    let TargetRef { provider, model } = target;
    let of = via.map_or_else(String::new, |other| format!(" of the chain `{other}`"));
    format!(
        "Warning: chain `{chain}`: its `default_voice` is the voice alias {}, which has no voice \
         for the target `{provider}/{}`{of}: a request with no `voice` is refused for that \
         target, and the chain moves on.",
        quoted_name(voice),
        shown(model)
    )
}

/// One warning for each chain named in `languages` of `chain` that no model
/// of it could serve in the language it is named for.
fn named_chains(name: &str, chain: &ChainConfig, config: &Config) -> Vec<String> {
    let refused = |other: &str, code: &str| {
        let held = config.chains.get(other);
        held.is_some_and(|held| refuses(held, code, config))
    };
    let message = |code: &str, other: &str| {
        format!(
            "Warning: chain `{name}`: `languages` names the chain `{other}` for `{code}`, but no \
             model of that chain lists a language that fits `{code}`: it would refuse every \
             request in that language."
        )
    };
    chain
        .languages
        .iter()
        .filter(|(code, other)| refused(other, code))
        .map(|(code, other)| message(code, other))
        .collect()
}

/// The warning that the `default_language` of `chain` is one that no model
/// of it speaks, when no chain of `languages` is chosen for that language.
fn default_language(name: &str, chain: &ChainConfig, config: &Config) -> Option<String> {
    let code = chain.default_language.as_deref()?;
    if chain.languages.get(code).is_some() || !refuses(chain, code, config) {
        return None;
    }
    Some(format!(
        "Warning: chain `{name}`: its `default_language` is `{code}` and its `languages` name no \
         chain for it, but no model of the chain lists a language that fits `{code}`: it would \
         refuse every request that has no language of its own."
    ))
}

/// Whether `chain` would refuse every request in the language `code`: it has
/// a target, and every target has a model whose manifest lists languages,
/// none of which fits `code`.
fn refuses(chain: &ChainConfig, code: &str, config: &Config) -> bool {
    let mut targets = chain.steps.iter().flat_map(|step| &step.targets).peekable();
    let listed = |target: &TargetRef| {
        let languages = languages_of(chain, target, config);
        !languages.is_empty() && !languages.iter().any(|listed| same_language(code, listed))
    };
    targets.peek().is_some() && targets.all(listed)
}

/// The languages the manifest lists for the model of `target`, on the side
/// of `chain`. Empty when it lists none, or the model, the provider entry or
/// its kind is not known.
fn languages_of(chain: &ChainConfig, target: &TargetRef, config: &Config) -> Vec<String> {
    let manifest = config
        .providers
        .get(&target.provider)
        .and_then(|entry| registry::manifest(&entry.kind));
    let models = manifest.map_or(&[][..], |manifest| manifest.models.as_slice());
    models
        .iter()
        .map(ModelInfo::from)
        .find(|model| model.kind == chain.kind && model.id == target.model)
        .map_or_else(Vec::new, |model| model.limits.languages)
}
