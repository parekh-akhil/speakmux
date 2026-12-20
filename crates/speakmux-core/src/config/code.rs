//! Language codes: the form the configuration allows, how two codes are
//! compared, and a table keyed by code.
//!
//! This is the one place that decides what makes two codes the same. The
//! case of a code never counts. A table finds a key equal to the whole code
//! asked for, else a key equal to its first part. A list of languages that a
//! model speaks is compared by first part alone (see [`same_language`]).

use std::iter::FromIterator;

/// The most characters a language code may have.
pub const MAX_LANGUAGE_CODE_LENGTH: usize = 35;

/// The fewest and the most letters of the first part of a code.
const FIRST_PART: std::ops::RangeInclusive<usize> = 2..=8;

/// The fewest and the most letters or digits of each later part.
const LATER_PART: std::ops::RangeInclusive<usize> = 1..=8;

/// Whether `text` has the form of a language code in the configuration:
/// parts joined by a single `-`, at most [`MAX_LANGUAGE_CODE_LENGTH`]
/// characters in all. The first part is 2 to 8 ASCII letters. Each later
/// part is 1 to 8 ASCII letters or digits. So `hi`, `hi-IN` and `zh-Hans-CN`
/// have the form, and `h`, `hi_IN`, `hi-` and `-hi` do not.
///
/// The case of the letters is not part of the form.
#[must_use]
pub fn is_language_code(text: &str) -> bool {
    if text.len() > MAX_LANGUAGE_CODE_LENGTH {
        return false;
    }
    let mut parts = text.split('-');
    let first = parts.next().unwrap_or_default();
    FIRST_PART.contains(&first.len())
        && first.bytes().all(|byte| byte.is_ascii_alphabetic())
        && parts.all(|part| {
            LATER_PART.contains(&part.len())
                && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

/// The part of `code` before the first `-`, or all of it.
fn first_part(code: &str) -> &str {
    code.split_once('-').map_or(code, |(first, _)| first)
}

/// Whether two codes are the same language: their first parts are equal
/// without regard to case, so `hi` and `hi-IN`, and `hi-IN` and `hi-US`,
/// are. A code with no first part is no language, not even its own.
///
/// This is the comparison with the languages a model lists. Looking a code
/// up in a table of the configuration is the stricter [`ByLanguage::get`].
#[must_use]
pub fn same_language(a: &str, b: &str) -> bool {
    let (a, b) = (first_part(a), first_part(b));
    !a.is_empty() && a.eq_ignore_ascii_case(b)
}

/// Values by language code: the voices of an alias, or the chains of
/// `[chains.<name>.languages]`.
///
/// A key is kept in the case it was written in and is compared without
/// regard to case. [`get`](Self::get) asks for a code in the order the
/// decision record gives: the key equal to the whole code, else the key equal
/// to its first part. So the code `hi-IN` finds the key `hi-IN`, else the key
/// `hi`; the code `hi` finds only the key `hi`, and never `hi-IN`.
///
/// Loading refuses two keys that differ only in case. A table built in code
/// that has two answers with the one that sorts first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByLanguage<T> {
    entries: Vec<(String, T)>,
}

impl<T> Default for ByLanguage<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<T> FromIterator<(String, T)> for ByLanguage<T> {
    /// Builds a table of the entries, ordered by code without regard to
    /// case. The codes are not checked: loading checks the form of those it
    /// reads.
    fn from_iter<I: IntoIterator<Item = (String, T)>>(entries: I) -> Self {
        let mut entries: Vec<(String, T)> = entries.into_iter().collect();
        entries.sort_by_cached_key(|(code, _)| code.to_ascii_lowercase());
        Self { entries }
    }
}

impl<T> ByLanguage<T> {
    /// The value for the language `code`: that of the key equal to the whole
    /// code, else that of the key equal to its first part, without regard to
    /// case. `None` when neither exists.
    #[must_use]
    pub fn get(&self, code: &str) -> Option<&T> {
        self.equal(code).or_else(|| self.equal(first_part(code)))
    }

    /// The value of the key equal to `code` as a whole, without regard to
    /// case.
    fn equal(&self, code: &str) -> Option<&T> {
        self.entries
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(code))
            .map(|(_, value)| value)
    }

    /// The entries by code without regard to case, each code in the case it
    /// was written in.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &T)> {
        self.entries
            .iter()
            .map(|(code, value)| (code.as_str(), value))
    }

    /// How many entries the table has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table has no entry.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
