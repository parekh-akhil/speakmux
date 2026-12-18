//! Checks of `[language]` and `[language.scripts]`, and of the language codes
//! that other tables write.

use std::collections::BTreeMap;

use toml::Spanned;

use super::error::Findings;
use super::names::{quoted, shown};
use super::raw::RawLanguage;
use super::values::percent;
use super::{ConfigErrorKind, LanguageConfig, MAX_LANGUAGE_CODE_LENGTH, Script, is_language_code};

/// Checks `[language]`. A value that is refused leaves its default in place,
/// and a finding says why.
pub(super) fn language(raw: &RawLanguage, out: &mut Findings) -> LanguageConfig {
    let default = LanguageConfig::default();
    let share = percent(raw.min_share_percent.as_ref(), "min_share_percent", out);
    LanguageConfig {
        detect: raw.detect.unwrap_or(default.detect),
        enforce: raw.enforce.unwrap_or(default.enforce),
        min_share_percent: share.unwrap_or(default.min_share_percent),
        scripts: raw
            .scripts
            .as_ref()
            .map_or(default.scripts, |written| scripts(written, out)),
    }
}

/// The scripts a file writes: each a known name, each with a language code.
/// No finding repeats a name that is not an ordinary, short one.
fn scripts(
    written: &BTreeMap<Spanned<String>, Spanned<String>>,
    out: &mut Findings,
) -> BTreeMap<Script, String> {
    let mut found = BTreeMap::new();
    for (name, code) in written {
        let script = Script::from_name(name.get_ref());
        if script.is_none() {
            out.push(
                name.span().start,
                ConfigErrorKind::UnknownScript,
                unknown_script(name.get_ref()),
            );
        }
        let code = code_of(code, out);
        if let (Some(script), Some(code)) = (script, code) {
            found.insert(script, code);
        }
    }
    found
}

fn unknown_script(name: &str) -> String {
    let known = quoted(Script::ALL.map(Script::name));
    match shown(name) {
        Some(name) => format!("{name} is not a script; the scripts are {known}"),
        None => format!(
            "this name is not a script, and it is not shown because it may be a secret; the \
             scripts are {known}"
        ),
    }
}

/// A language code written at `raw`'s place, when it has the form of one.
/// The finding does not repeat it.
pub(super) fn code_of(raw: &Spanned<String>, out: &mut Findings) -> Option<String> {
    if is_language_code(raw.get_ref()) {
        return Some(raw.get_ref().clone());
    }
    out.push(
        raw.span().start,
        ConfigErrorKind::InvalidLanguage,
        format!(
            "a language code is parts joined by a single `-`, at most {MAX_LANGUAGE_CODE_LENGTH} \
             characters in all: the first part has 2 to 8 letters, each later part 1 to 8 letters \
             or digits; what is written here is not shown"
        ),
    );
    None
}

/// The entries of a table that `entries` gives, keyed by language codes, in
/// the order they are written, each with its code, or `None` when its key is
/// refused (it lacks the form of a code, or equals the key of an earlier
/// entry without regard to case, which is reported), and the byte offset of
/// the key. `list` names the table
/// for the finding. No finding repeats a key. The value of a refused entry
/// is still given, so that the caller checks it: a problem of a value is not
/// hidden by a problem of its key.
pub(super) fn coded<'a, V>(
    entries: impl IntoIterator<Item = (&'a Spanned<String>, V)>,
    list: &str,
    out: &mut Findings,
) -> Vec<(Option<String>, usize, V)> {
    let mut entries: Vec<_> = entries.into_iter().collect();
    entries.sort_by_key(|(key, _)| key.span().start);
    let mut seen: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for (key, value) in entries {
        let code = code_of(key, out).filter(|code| {
            let again = seen
                .iter()
                .any(|earlier| earlier.eq_ignore_ascii_case(code));
            if again {
                out.push(
                    key.span().start,
                    ConfigErrorKind::Duplicate,
                    format!(
                        "this code is already in {list}; codes are compared without regard to \
                         case"
                    ),
                );
            }
            !again
        });
        seen.extend(code.clone());
        found.push((code, key.span().start, value));
    }
    found
}
