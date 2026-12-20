//! Checks of what a chain says about voices and languages: `default_voice`,
//! `default_language` and `[chains.<name>.languages]`.

use std::collections::BTreeMap;

use toml::Spanned;

use super::error::Findings;
use super::language_check::{code_of, coded};
use super::names::{is_shown_name, quoted, shown, voice};
use super::raw::RawChain;
use super::{ByLanguage, ChainKind, ConfigErrorKind};

/// The key that is no language: in an alias it is the voice for any other
/// language, and here it is refused.
const DEFAULT: &str = "default";

/// What the chains that name each other need to know of one another.
#[derive(Debug, Clone, Copy)]
pub(super) struct Facts {
    /// The kind the chain writes, when it writes one that is allowed.
    pub kind: Option<ChainKind>,
    /// Whether the chain has a `languages` table with an entry.
    pub has_languages: bool,
}

/// The facts about each chain of the file, by name.
pub(super) fn facts(chains: &BTreeMap<Spanned<String>, RawChain>) -> BTreeMap<&str, Facts> {
    chains
        .iter()
        .map(|(name, raw)| {
            let kind = raw.kind.as_ref().and_then(|kind| {
                ChainKind::ALL
                    .into_iter()
                    .find(|known| known.name() == kind.get_ref())
            });
            let facts = Facts {
                kind,
                has_languages: !raw.languages.is_empty(),
            };
            (name.get_ref().as_str(), facts)
        })
        .collect()
}

/// What a chain sets for the voice and language of a request.
pub(super) struct Defaults {
    /// `default_voice`.
    pub voice: Option<String>,
    /// `default_language`.
    pub language: Option<String>,
}

/// Checks `default_voice` and `default_language` of a chain of the kind
/// `kind`, which is `None` when the chain's own `kind` is wrong. Only a chain
/// of text to speech may set either.
pub(super) fn defaults(raw: &RawChain, kind: Option<ChainKind>, out: &mut Findings) -> Defaults {
    if kind == Some(ChainKind::Stt) {
        for (key, written) in [
            ("default_voice", &raw.default_voice),
            ("default_language", &raw.default_language),
        ] {
            if let Some(written) = written {
                out.push(
                    written.span().start,
                    ConfigErrorKind::WrongChainKind,
                    format!(
                        "`{key}` is for a chain of text to speech; this chain's `kind` is \"stt\""
                    ),
                );
            }
        }
        return Defaults {
            voice: None,
            language: None,
        };
    }
    Defaults {
        voice: raw
            .default_voice
            .as_ref()
            .and_then(|written| voice(written.span().start, written.get_ref(), out)),
        language: raw
            .default_language
            .as_ref()
            .and_then(|written| code_of(written, out)),
    }
}

/// The chains that `languages` of the chain named `own`, of kind `kind`,
/// maps each language code to. Each must be another chain of the file, of
/// the same kind, with no `languages` of its own.
pub(super) fn languages(
    own: &str,
    kind: Option<ChainKind>,
    raw: &RawChain,
    chains: &BTreeMap<&str, Facts>,
    out: &mut Findings,
) -> ByLanguage<String> {
    let mut found = Vec::new();
    for (code, at, name) in coded(&raw.languages, "`languages`", out) {
        let known = names_a_chain(own, kind, name, chains, out);
        let code = code.filter(|code| not_default(code, at, out));
        if let (Some(code), true) = (code, known) {
            found.push((code, name.get_ref().clone()));
        }
    }
    found.into_iter().collect()
}

/// Whether the key `code`, written at byte `at`, is no `default` in any
/// case. `default` has the form of a code but is refused here: it would be a
/// fallback that nothing consults.
fn not_default(code: &str, at: usize, out: &mut Findings) -> bool {
    let is_default = code.eq_ignore_ascii_case(DEFAULT);
    if is_default {
        out.push(
            at,
            ConfigErrorKind::InvalidLanguage,
            format!(
                "`{DEFAULT}` is not a language here: the chain itself serves every other \
                 language, so no entry is needed"
            ),
        );
    }
    !is_default
}

/// Whether `written` names a chain that a language of the chain `own` may
/// name. If not, a finding says why, without repeating the name unless it
/// is an ordinary, short one.
fn names_a_chain(
    own: &str,
    kind: Option<ChainKind>,
    written: &Spanned<String>,
    chains: &BTreeMap<&str, Facts>,
    out: &mut Findings,
) -> bool {
    let name = written.get_ref().as_str();
    let (found, message) = if name == own {
        (
            ConfigErrorKind::NestedLanguageChain,
            "a language cannot name the chain itself".to_owned(),
        )
    } else if let Some(other) = chains.get(name) {
        match (kind, other.kind) {
            (Some(own), Some(theirs)) if own != theirs => (
                ConfigErrorKind::WrongChainKind,
                format!(
                    "a language must name a chain of the same kind as this chain, \"{own}\"; \
                     the chain it names has the kind \"{theirs}\""
                ),
            ),
            _ if other.has_languages => (
                ConfigErrorKind::NestedLanguageChain,
                "the chain this language names has `languages` of its own; a language names a \
                 chain without any, so that a request moves by one hop at most"
                    .to_owned(),
            ),
            _ => return true,
        }
    } else {
        (ConfigErrorKind::UnknownChain, unknown_chain(name, chains))
    };
    out.push(written.span().start, found, message);
    false
}

/// The message for a language that names no chain of the file.
fn unknown_chain(name: &str, chains: &BTreeMap<&str, Facts>) -> String {
    let named = shown(name).map_or_else(
        || {
            "the chain this language names, which is not shown because it may be a secret, is not \
             defined"
                .to_owned()
        },
        |name| format!("no chain named {name} is defined"),
    );
    let listed = quoted(chains.keys().copied().filter(|name| is_shown_name(name)));
    if listed.is_empty() {
        named
    } else {
        format!("{named}; the chains are {listed}")
    }
}
