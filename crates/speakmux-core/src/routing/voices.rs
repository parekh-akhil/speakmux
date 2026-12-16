//! The voice of a text-to-speech request for one target: what a voice alias
//! of the configuration stands for there.
//!
//! An alias is one name that stands for a voice of each target
//! (`[voices.aliases.<name>]`). [`voice_for`] is the one rule of what a
//! target is asked for: an alias gives the target's own voice or none, and
//! any other name is the voice as written. This part only looks the voice
//! up. Whether the target offers it, and that a target without one is
//! refused, is for the check of the [`limits`](super::limits).
//!
//! The name of an alias comes before a voice of the same name that a
//! provider has, and is compared as written, with its case. With `enabled`
//! of `[voices]` off no name is an alias.

use crate::config::{TargetRef, VoicesConfig};

/// The voice `target` is asked for when a request names the voice `asked`
/// and its language is `language`.
///
/// When `asked` is the name of an alias of `config`, it is the voice the
/// alias has for the target: that of its `provider/model` before that of its
/// provider entry, and of those the voice for `language`, else the default
/// one. `None` means that the alias has no voice for the target, which must
/// then not be called: the name of an alias is never sent to a provider.
///
/// When `asked` is no alias, or `config` has `enabled` off, it is `asked`.
#[must_use]
pub fn voice_for<'a>(
    config: &'a VoicesConfig,
    asked: &'a str,
    target: &TargetRef,
    language: Option<&str>,
) -> Option<&'a str> {
    match config.aliases.get(asked).filter(|_| config.enabled) {
        Some(alias) => Some(alias.voices_for(target)?.voice(language)),
        None => Some(asked),
    }
}

/// The names of the aliases of `config` that have a voice, for any language,
/// on at least one of `targets`, sorted. None when `config` has `enabled`
/// off.
#[must_use]
pub fn names_with_a_voice<'a>(config: &'a VoicesConfig, targets: &[&TargetRef]) -> Vec<&'a str> {
    config
        .aliases
        .iter()
        .filter(|(_, alias)| {
            config.enabled
                && targets
                    .iter()
                    .any(|target| alias.voices_for(target).is_some())
        })
        .map(|(name, _)| name.as_str())
        .collect()
}
