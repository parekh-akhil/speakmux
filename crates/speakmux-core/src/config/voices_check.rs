//! Checks of `[voices]` and the alias tables under it.
//!
//! The aliases are checked whether or not `enabled` is set, as the other
//! parts of the file are checked while their switch is off.

use std::collections::{BTreeMap, BTreeSet};

use toml::Spanned;

use super::chains::{known_provider, target};
use super::error::Findings;
use super::language_check::coded;
use super::names::{display_name, entry_name, voice};
use super::raw::{RawVoice, RawVoices};
use super::{AliasTarget, ByLanguage, ConfigErrorKind, VoiceAlias, Voices, VoicesConfig};

/// The key of a table of voices that is the voice for any other language.
const DEFAULT: &str = "default";

/// What one alias table writes: a target for each key, and its voice.
type Written = BTreeMap<Spanned<String>, Spanned<RawVoice>>;

/// Checks `[voices]`. `providers` are the names of the provider entries.
pub(super) fn voices(
    raw: &RawVoices,
    providers: &BTreeSet<&str>,
    out: &mut Findings,
) -> VoicesConfig {
    VoicesConfig {
        enabled: raw.enabled.unwrap_or(VoicesConfig::default().enabled),
        aliases: raw
            .aliases
            .iter()
            .map(|(name, written)| (name.get_ref().clone(), alias(name, written, providers, out)))
            .collect(),
        display_names: raw
            .display_names
            .iter()
            .filter_map(|(name, shown)| {
                let known = raw
                    .aliases
                    .keys()
                    .any(|alias| alias.get_ref() == name.get_ref());
                if !known {
                    out.push(
                        name.span().start,
                        ConfigErrorKind::UnknownAlias,
                        "a key of `[voices.display_names]` must be the name of an alias of \
                         `[voices.aliases]`"
                            .to_owned(),
                    );
                }
                let shown = display_name(Some(shown), out)?;
                known.then(|| (name.get_ref().clone(), shown))
            })
            .collect(),
    }
}

fn alias(
    name: &Spanned<String>,
    written: &Written,
    providers: &BTreeSet<&str>,
    out: &mut Findings,
) -> VoiceAlias {
    entry_name(name, "an alias name", out);
    if written.is_empty() {
        out.push(
            name.span().start,
            ConfigErrorKind::NoVoices,
            "an alias needs at least one `provider` or `provider/model` with a voice".to_owned(),
        );
    }
    let mut targets: Vec<(AliasTarget, Voices)> = written
        .iter()
        .filter_map(|(key, value)| {
            let at = alias_target(key, providers, out);
            let voices = voices_of(value, out);
            Some((at?, voices?))
        })
        .collect();
    targets.sort_by(|(a, _), (b, _)| a.cmp(b));
    VoiceAlias { targets }
}

/// A key of an alias table: a provider entry, or a `provider/model`. Either
/// names a provider the file configures.
fn alias_target(
    key: &Spanned<String>,
    providers: &BTreeSet<&str>,
    out: &mut Findings,
) -> Option<AliasTarget> {
    if key.get_ref().contains('/') {
        let found = target(key, providers, out)?;
        return Some(AliasTarget {
            provider: found.provider,
            model: Some(found.model),
        });
    }
    let what = "this key of an alias";
    known_provider(key.span().start, key.get_ref(), what, providers, out).then(|| AliasTarget {
        provider: key.get_ref().clone(),
        model: None,
    })
}

/// A voice, or a table of voices with a `default`.
fn voices_of(raw: &Spanned<RawVoice>, out: &mut Findings) -> Option<Voices> {
    let at = raw.span().start;
    let table = match raw.get_ref() {
        RawVoice::Plain(text) => {
            let default = voice(at, text, out)?;
            return Some(Voices {
                default,
                languages: ByLanguage::default(),
            });
        }
        RawVoice::ByLanguage(table) => table,
    };
    let default = table.iter().find(|(key, _)| key.get_ref() == DEFAULT);
    let miscased = miscased_defaults(table, default.is_some(), out);
    if default.is_none() {
        out.push(at, ConfigErrorKind::MissingKey, no_default(miscased));
    }
    let default = default.and_then(|(_, written)| voice_of(written, out));
    let others = table
        .iter()
        .filter(|(key, _)| !key.get_ref().eq_ignore_ascii_case(DEFAULT));
    let languages: ByLanguage<String> = coded(others, "this table of voices", out)
        .into_iter()
        .filter_map(|(code, _, written)| {
            let voice = voice_of(written, out);
            Some((code?, voice?))
        })
        .collect();
    Some(Voices {
        default: default?,
        languages,
    })
}

/// Checks each key of `table` that is `default` in another case: its voice
/// as that of any other key, and, when `table` also has `default`
/// (`has_default`), that it is written twice. Whether there is such a key.
fn miscased_defaults(
    table: &BTreeMap<Spanned<String>, Spanned<String>>,
    has_default: bool,
    out: &mut Findings,
) -> bool {
    let mut any = false;
    for (key, written) in table
        .iter()
        .filter(|(key, _)| is_default_in_another_case(key))
    {
        any = true;
        voice_of(written, out);
        if has_default {
            out.push(
                key.span().start,
                ConfigErrorKind::Duplicate,
                format!("`{DEFAULT}` is written twice, in another case; the key is `{DEFAULT}`"),
            );
        }
    }
    any
}

/// The message for a table of voices without `default`.
fn no_default(written_in_another_case: bool) -> String {
    let needs = format!("a table of voices needs `{DEFAULT}`, the voice for any other language");
    if written_in_another_case {
        format!("{needs}; it is written in another case, and the key is `{DEFAULT}` in lowercase")
    } else {
        needs
    }
}

fn voice_of(raw: &Spanned<String>, out: &mut Findings) -> Option<String> {
    voice(raw.span().start, raw.get_ref(), out)
}

fn is_default_in_another_case(key: &Spanned<String>) -> bool {
    key.get_ref() != DEFAULT && key.get_ref().eq_ignore_ascii_case(DEFAULT)
}
