//! Finding the language of a text from the script it is written in.
//!
//! A script is not a language: Devanagari writes Hindi, Marathi and Nepali,
//! and Hindi written in Latin letters is not found. The configuration says
//! which language each script stands for (`[language.scripts]`), and a
//! client that knows the language sends it.

use crate::config::{LanguageConfig, Script};

use super::script_table::lookup;

/// Finds the language of `text` from its script, by the rules of
/// `[language]` in `config`.
///
/// Only letters are counted: a character with the Unicode property
/// Alphabetic, so the vowel signs of an Indic script count with it, and
/// digits, spaces, punctuation and the dandas do not. A letter belongs to the
/// script Unicode gives it (`Scripts.txt` of the version of
/// `char::UNICODE_VERSION`); an alphabetic character of script Common or
/// Inherited, or of a script that `config` does not name, counts in the total
/// only. Of the scripts in `config.scripts`, the one with the most letters
/// wins, and when two have as many the one first by name; it is found only if
/// its letters are at least `min_share_percent` of all the letters of the
/// text, of any script, compared in whole numbers without rounding. Japanese
/// is written in kana and Han together, so when `config` names kana and a
/// twentieth of the two or more is kana, the letters of Han count as kana.
/// The answer is the language the configuration gives that script, borrowed from
/// `config`.
///
/// `None` when `config.detect` is `false`, when the text has no letters, when
/// no named script has a letter in it, and when the winner falls short of its
/// share. `enforce` plays no part here.
///
/// The text is read once, and nothing grows with its length. A character of
/// those scripts is judged by one search of a table, an ASCII character by
/// its byte, and only another character by `char::is_alphabetic`. The answer
/// is the same for the same text and configuration.
#[must_use]
pub fn detect<'c>(text: &str, config: &'c LanguageConfig) -> Option<&'c str> {
    if !config.detect {
        return None;
    }
    let mut letters = [0_usize; Script::ALL.len()];
    let mut all = 0_usize;
    for c in text.chars() {
        if c.is_ascii() {
            all += usize::from(c.is_ascii_alphabetic());
        } else if let Some((script, letter)) = lookup(c) {
            if letter {
                all += 1;
                letters[script as usize] += 1;
            }
        } else if c.is_alphabetic() {
            all += 1;
        }
    }
    let japanese = letters[Script::Kana as usize] + letters[Script::Han as usize];
    if config.scripts.contains_key(&Script::Kana)
        && letters[Script::Kana as usize] > 0
        && wide(letters[Script::Kana as usize]) * KANA_PART >= wide(japanese)
    {
        letters[Script::Kana as usize] = japanese;
        letters[Script::Han as usize] = 0;
    }
    let mut best: Option<(usize, &str)> = None;
    for (script, code) in &config.scripts {
        let count = letters[*script as usize];
        if count > best.map_or(0, |(most, _)| most) {
            best = Some((count, code));
        }
    }
    let (count, code) = best?;
    let reached = wide(count) * 100 >= u128::from(config.min_share_percent) * wide(all);
    reached.then_some(code)
}

/// One letter in this many is kana at least in a Japanese text. A headline
/// may have only one or two; a Chinese text has none but in a quotation.
const KANA_PART: u128 = 20;

/// `count` as a number that a product with 100 cannot overflow.
fn wide(count: usize) -> u128 {
    u128::try_from(count).unwrap_or(u128::MAX / 128)
}
