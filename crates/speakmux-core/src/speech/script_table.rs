//! The ranges of code points of the ten scripts that `[language.scripts]` may
//! name, as Unicode's `Scripts.txt` gives them.
//!
//! The table is taken from `Scripts.txt` of Unicode 18.0.0, the version the
//! standard library's `char::is_alphabetic` knows (`char::UNICODE_VERSION`),
//! so a character that the library calls a letter has its script here. It
//! holds every range of the ten scripts, including the extended blocks and the
//! presentation forms of Arabic, and also the digits, signs and punctuation
//! that belong to a script: whether a character is a letter is a question
//! for `is_alphabetic`, which `script_of` leaves to its caller. Adjacent
//! ranges of one script are one entry. A character of script Common or
//! Inherited, or of any other script, is in no entry.
//!
//! The entries are sorted and do not overlap, which `script_of` relies on.

use crate::config::Script;

/// First code point, last code point (both inclusive) and script, sorted by
/// first code point.
const RANGES: &[(u32, u32, Script)] = &[
    (0x0600, 0x0604, Script::Arabic),
    (0x0606, 0x060B, Script::Arabic),
    (0x060D, 0x061A, Script::Arabic),
    (0x061C, 0x061E, Script::Arabic),
    (0x0620, 0x063F, Script::Arabic),
    (0x0641, 0x064A, Script::Arabic),
    (0x0656, 0x066F, Script::Arabic),
    (0x0671, 0x06DC, Script::Arabic),
    (0x06DE, 0x06FF, Script::Arabic),
    (0x0750, 0x077F, Script::Arabic),
    (0x0870, 0x0891, Script::Arabic),
    (0x0897, 0x08E1, Script::Arabic),
    (0x08E3, 0x08FF, Script::Arabic),
    (0x0900, 0x0950, Script::Devanagari),
    (0x0955, 0x0963, Script::Devanagari),
    (0x0966, 0x097F, Script::Devanagari),
    (0x0980, 0x0983, Script::Bengali),
    (0x0985, 0x098C, Script::Bengali),
    (0x098F, 0x0990, Script::Bengali),
    (0x0993, 0x09A8, Script::Bengali),
    (0x09AA, 0x09B0, Script::Bengali),
    (0x09B2, 0x09B2, Script::Bengali),
    (0x09B6, 0x09B9, Script::Bengali),
    (0x09BC, 0x09C4, Script::Bengali),
    (0x09C7, 0x09C8, Script::Bengali),
    (0x09CB, 0x09CE, Script::Bengali),
    (0x09D7, 0x09D7, Script::Bengali),
    (0x09DC, 0x09DD, Script::Bengali),
    (0x09DF, 0x09E3, Script::Bengali),
    (0x09E6, 0x09FE, Script::Bengali),
    (0x0A01, 0x0A03, Script::Gurmukhi),
    (0x0A05, 0x0A0A, Script::Gurmukhi),
    (0x0A0F, 0x0A10, Script::Gurmukhi),
    (0x0A13, 0x0A28, Script::Gurmukhi),
    (0x0A2A, 0x0A30, Script::Gurmukhi),
    (0x0A32, 0x0A33, Script::Gurmukhi),
    (0x0A35, 0x0A36, Script::Gurmukhi),
    (0x0A38, 0x0A39, Script::Gurmukhi),
    (0x0A3C, 0x0A3C, Script::Gurmukhi),
    (0x0A3E, 0x0A42, Script::Gurmukhi),
    (0x0A47, 0x0A48, Script::Gurmukhi),
    (0x0A4B, 0x0A4D, Script::Gurmukhi),
    (0x0A51, 0x0A51, Script::Gurmukhi),
    (0x0A59, 0x0A5C, Script::Gurmukhi),
    (0x0A5E, 0x0A5E, Script::Gurmukhi),
    (0x0A66, 0x0A76, Script::Gurmukhi),
    (0x0A81, 0x0A83, Script::Gujarati),
    (0x0A85, 0x0A8D, Script::Gujarati),
    (0x0A8F, 0x0A91, Script::Gujarati),
    (0x0A93, 0x0AA8, Script::Gujarati),
    (0x0AAA, 0x0AB0, Script::Gujarati),
    (0x0AB2, 0x0AB3, Script::Gujarati),
    (0x0AB5, 0x0AB9, Script::Gujarati),
    (0x0ABC, 0x0AC5, Script::Gujarati),
    (0x0AC7, 0x0AC9, Script::Gujarati),
    (0x0ACB, 0x0ACD, Script::Gujarati),
    (0x0AD0, 0x0AD0, Script::Gujarati),
    (0x0AE0, 0x0AE3, Script::Gujarati),
    (0x0AE6, 0x0AF1, Script::Gujarati),
    (0x0AF9, 0x0AFF, Script::Gujarati),
    (0x0B01, 0x0B03, Script::Odia),
    (0x0B05, 0x0B0C, Script::Odia),
    (0x0B0F, 0x0B10, Script::Odia),
    (0x0B13, 0x0B28, Script::Odia),
    (0x0B2A, 0x0B30, Script::Odia),
    (0x0B32, 0x0B33, Script::Odia),
    (0x0B35, 0x0B39, Script::Odia),
    (0x0B3C, 0x0B44, Script::Odia),
    (0x0B47, 0x0B48, Script::Odia),
    (0x0B4B, 0x0B4D, Script::Odia),
    (0x0B53, 0x0B57, Script::Odia),
    (0x0B5C, 0x0B5D, Script::Odia),
    (0x0B5F, 0x0B63, Script::Odia),
    (0x0B66, 0x0B77, Script::Odia),
    (0x0B82, 0x0B83, Script::Tamil),
    (0x0B85, 0x0B8A, Script::Tamil),
    (0x0B8E, 0x0B90, Script::Tamil),
    (0x0B92, 0x0B95, Script::Tamil),
    (0x0B99, 0x0B9A, Script::Tamil),
    (0x0B9C, 0x0B9C, Script::Tamil),
    (0x0B9E, 0x0B9F, Script::Tamil),
    (0x0BA3, 0x0BA4, Script::Tamil),
    (0x0BA8, 0x0BAA, Script::Tamil),
    (0x0BAE, 0x0BB9, Script::Tamil),
    (0x0BBE, 0x0BC2, Script::Tamil),
    (0x0BC6, 0x0BC8, Script::Tamil),
    (0x0BCA, 0x0BCD, Script::Tamil),
    (0x0BD0, 0x0BD0, Script::Tamil),
    (0x0BD7, 0x0BD7, Script::Tamil),
    (0x0BE6, 0x0BFA, Script::Tamil),
    (0x0C00, 0x0C0C, Script::Telugu),
    (0x0C0E, 0x0C10, Script::Telugu),
    (0x0C12, 0x0C28, Script::Telugu),
    (0x0C2A, 0x0C39, Script::Telugu),
    (0x0C3C, 0x0C44, Script::Telugu),
    (0x0C46, 0x0C48, Script::Telugu),
    (0x0C4A, 0x0C4D, Script::Telugu),
    (0x0C55, 0x0C56, Script::Telugu),
    (0x0C58, 0x0C5A, Script::Telugu),
    (0x0C5C, 0x0C5D, Script::Telugu),
    (0x0C60, 0x0C63, Script::Telugu),
    (0x0C66, 0x0C6F, Script::Telugu),
    (0x0C77, 0x0C7F, Script::Telugu),
    (0x0C80, 0x0C8C, Script::Kannada),
    (0x0C8E, 0x0C90, Script::Kannada),
    (0x0C92, 0x0CA8, Script::Kannada),
    (0x0CAA, 0x0CB3, Script::Kannada),
    (0x0CB5, 0x0CB9, Script::Kannada),
    (0x0CBC, 0x0CC4, Script::Kannada),
    (0x0CC6, 0x0CC8, Script::Kannada),
    (0x0CCA, 0x0CCD, Script::Kannada),
    (0x0CD5, 0x0CD6, Script::Kannada),
    (0x0CDC, 0x0CDE, Script::Kannada),
    (0x0CE0, 0x0CE3, Script::Kannada),
    (0x0CE6, 0x0CEF, Script::Kannada),
    (0x0CF1, 0x0CF3, Script::Kannada),
    (0x0D00, 0x0D0C, Script::Malayalam),
    (0x0D0E, 0x0D10, Script::Malayalam),
    (0x0D12, 0x0D44, Script::Malayalam),
    (0x0D46, 0x0D48, Script::Malayalam),
    (0x0D4A, 0x0D4F, Script::Malayalam),
    (0x0D54, 0x0D63, Script::Malayalam),
    (0x0D66, 0x0D7F, Script::Malayalam),
    (0xA8E0, 0xA8FF, Script::Devanagari),
    (0xFB50, 0xFD3D, Script::Arabic),
    (0xFD40, 0xFDCF, Script::Arabic),
    (0xFDF0, 0xFDFF, Script::Arabic),
    (0xFE70, 0xFE74, Script::Arabic),
    (0xFE76, 0xFEFC, Script::Arabic),
    (0x10E60, 0x10E7E, Script::Arabic),
    (0x10EC2, 0x10EC7, Script::Arabic),
    (0x10EC9, 0x10EEE, Script::Arabic),
    (0x10EF0, 0x10EFF, Script::Arabic),
    (0x11B00, 0x11B0A, Script::Devanagari),
    (0x11DF0, 0x11DF1, Script::Bengali),
    (0x11FC0, 0x11FF1, Script::Tamil),
    (0x11FFF, 0x11FFF, Script::Tamil),
    (0x1EE00, 0x1EE03, Script::Arabic),
    (0x1EE05, 0x1EE1F, Script::Arabic),
    (0x1EE21, 0x1EE22, Script::Arabic),
    (0x1EE24, 0x1EE24, Script::Arabic),
    (0x1EE27, 0x1EE27, Script::Arabic),
    (0x1EE29, 0x1EE32, Script::Arabic),
    (0x1EE34, 0x1EE37, Script::Arabic),
    (0x1EE39, 0x1EE39, Script::Arabic),
    (0x1EE3B, 0x1EE3B, Script::Arabic),
    (0x1EE42, 0x1EE42, Script::Arabic),
    (0x1EE47, 0x1EE47, Script::Arabic),
    (0x1EE49, 0x1EE49, Script::Arabic),
    (0x1EE4B, 0x1EE4B, Script::Arabic),
    (0x1EE4D, 0x1EE4F, Script::Arabic),
    (0x1EE51, 0x1EE52, Script::Arabic),
    (0x1EE54, 0x1EE54, Script::Arabic),
    (0x1EE57, 0x1EE57, Script::Arabic),
    (0x1EE59, 0x1EE59, Script::Arabic),
    (0x1EE5B, 0x1EE5B, Script::Arabic),
    (0x1EE5D, 0x1EE5D, Script::Arabic),
    (0x1EE5F, 0x1EE5F, Script::Arabic),
    (0x1EE61, 0x1EE62, Script::Arabic),
    (0x1EE64, 0x1EE64, Script::Arabic),
    (0x1EE67, 0x1EE6A, Script::Arabic),
    (0x1EE6C, 0x1EE72, Script::Arabic),
    (0x1EE74, 0x1EE77, Script::Arabic),
    (0x1EE79, 0x1EE7C, Script::Arabic),
    (0x1EE7E, 0x1EE7E, Script::Arabic),
    (0x1EE80, 0x1EE89, Script::Arabic),
    (0x1EE8B, 0x1EE9B, Script::Arabic),
    (0x1EEA1, 0x1EEA3, Script::Arabic),
    (0x1EEA5, 0x1EEA9, Script::Arabic),
    (0x1EEAB, 0x1EEBB, Script::Arabic),
    (0x1EEF0, 0x1EEF1, Script::Arabic),
];

/// The script `c` belongs to, if it is one of the ten.
pub(super) fn script_of(c: char) -> Option<Script> {
    let point = u32::from(c);
    let at = RANGES.partition_point(|&(_, last, _)| last < point);
    let &(first, _, script) = RANGES.get(at)?;
    (first <= point).then_some(script)
}

#[cfg(test)]
mod tests {
    use super::{RANGES, script_of};
    use crate::config::Script;

    /// `script_of` searches the table by bisection, which needs it sorted
    /// with each entry after the last code point of the one before.
    #[test]
    fn the_table_is_sorted_and_does_not_overlap() {
        for pair in RANGES.windows(2) {
            assert!(pair[0].0 <= pair[0].1, "{:04X}", pair[0].0);
            assert!(pair[0].1 < pair[1].0, "{:04X}", pair[1].0);
        }
        assert!(RANGES.last().is_some_and(|last| last.0 <= last.1));
    }

    #[test]
    fn every_end_of_every_range_is_found_and_the_next_point_is_not_of_it() {
        for &(first, last, script) in RANGES {
            for point in [first, last] {
                let found = char::from_u32(point).and_then(script_of);
                assert_eq!(found, Some(script), "{point:04X}");
            }
            let after = char::from_u32(last + 1).and_then(script_of);
            assert_ne!(after, Some(script), "{:04X}", last + 1);
        }
    }

    #[test]
    fn every_script_has_ranges() {
        for script in Script::ALL {
            assert!(RANGES.iter().any(|entry| entry.2 == script), "{script}");
        }
    }
}
