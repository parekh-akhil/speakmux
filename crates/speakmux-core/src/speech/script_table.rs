//! The ranges of code points of the ten scripts that `[language.scripts]` may
//! name, as Unicode's `Scripts.txt` gives them, and whether each is a letter.
//!
//! The table is taken from `Scripts.txt` of Unicode 18.0.0, the version of
//! `char::UNICODE_VERSION` in the toolchain it was made with. It holds every
//! range of the ten scripts, including the extended blocks and the
//! presentation forms of Arabic. A range from the file is cut where
//! `char::is_alphabetic` changes its answer, and each entry says which it is,
//! so that `detect` asks the table alone about a character of these scripts,
//! digits, signs and viramas included, and the standard library only about a
//! character outside them. Adjacent entries of one script and one answer are
//! one. A character of script Common or Inherited, or of any other script, is
//! in no entry.
//!
//! The entries are sorted and do not overlap, which `lookup` relies on. When
//! the toolchain brings another Unicode version, a test of this file fails,
//! even where no flag changes, since a new version may add letters to these
//! scripts outside the ranges below; make the table again from the
//! `Scripts.txt` of that version, cutting its ranges where `is_alphabetic`
//! changes, and name the version above and in the test.

use crate::config::Script;

/// First code point, last code point (both inclusive), script, and whether
/// every code point of the entry is alphabetic (`false`: none is). Sorted by
/// first code point.
const RANGES: &[(u32, u32, Script, bool)] = &[
    (0x0600, 0x0604, Script::Arabic, false),
    (0x0606, 0x060B, Script::Arabic, false),
    (0x060D, 0x060F, Script::Arabic, false),
    (0x0610, 0x061A, Script::Arabic, true),
    (0x061C, 0x061E, Script::Arabic, false),
    (0x0620, 0x063F, Script::Arabic, true),
    (0x0641, 0x064A, Script::Arabic, true),
    (0x0656, 0x0657, Script::Arabic, true),
    (0x0658, 0x0658, Script::Arabic, false),
    (0x0659, 0x065F, Script::Arabic, true),
    (0x0660, 0x066D, Script::Arabic, false),
    (0x066E, 0x066F, Script::Arabic, true),
    (0x0671, 0x06D3, Script::Arabic, true),
    (0x06D4, 0x06D4, Script::Arabic, false),
    (0x06D5, 0x06DC, Script::Arabic, true),
    (0x06DE, 0x06E0, Script::Arabic, false),
    (0x06E1, 0x06E8, Script::Arabic, true),
    (0x06E9, 0x06EC, Script::Arabic, false),
    (0x06ED, 0x06EF, Script::Arabic, true),
    (0x06F0, 0x06F9, Script::Arabic, false),
    (0x06FA, 0x06FC, Script::Arabic, true),
    (0x06FD, 0x06FE, Script::Arabic, false),
    (0x06FF, 0x06FF, Script::Arabic, true),
    (0x0750, 0x077F, Script::Arabic, true),
    (0x0870, 0x0887, Script::Arabic, true),
    (0x0888, 0x0888, Script::Arabic, false),
    (0x0889, 0x088F, Script::Arabic, true),
    (0x0890, 0x0891, Script::Arabic, false),
    (0x0897, 0x0897, Script::Arabic, true),
    (0x0898, 0x089F, Script::Arabic, false),
    (0x08A0, 0x08C9, Script::Arabic, true),
    (0x08CA, 0x08D3, Script::Arabic, false),
    (0x08D4, 0x08DF, Script::Arabic, true),
    (0x08E0, 0x08E1, Script::Arabic, false),
    (0x08E3, 0x08E9, Script::Arabic, true),
    (0x08EA, 0x08EF, Script::Arabic, false),
    (0x08F0, 0x08FF, Script::Arabic, true),
    (0x0900, 0x093B, Script::Devanagari, true),
    (0x093C, 0x093C, Script::Devanagari, false),
    (0x093D, 0x094C, Script::Devanagari, true),
    (0x094D, 0x094D, Script::Devanagari, false),
    (0x094E, 0x0950, Script::Devanagari, true),
    (0x0955, 0x0963, Script::Devanagari, true),
    (0x0966, 0x0970, Script::Devanagari, false),
    (0x0971, 0x097F, Script::Devanagari, true),
    (0x0980, 0x0983, Script::Bengali, true),
    (0x0985, 0x098C, Script::Bengali, true),
    (0x098F, 0x0990, Script::Bengali, true),
    (0x0993, 0x09A8, Script::Bengali, true),
    (0x09AA, 0x09B0, Script::Bengali, true),
    (0x09B2, 0x09B2, Script::Bengali, true),
    (0x09B6, 0x09B9, Script::Bengali, true),
    (0x09BC, 0x09BC, Script::Bengali, false),
    (0x09BD, 0x09C4, Script::Bengali, true),
    (0x09C7, 0x09C8, Script::Bengali, true),
    (0x09CB, 0x09CC, Script::Bengali, true),
    (0x09CD, 0x09CD, Script::Bengali, false),
    (0x09CE, 0x09CE, Script::Bengali, true),
    (0x09D7, 0x09D7, Script::Bengali, true),
    (0x09DC, 0x09DD, Script::Bengali, true),
    (0x09DF, 0x09E3, Script::Bengali, true),
    (0x09E6, 0x09EF, Script::Bengali, false),
    (0x09F0, 0x09F1, Script::Bengali, true),
    (0x09F2, 0x09FB, Script::Bengali, false),
    (0x09FC, 0x09FC, Script::Bengali, true),
    (0x09FD, 0x09FE, Script::Bengali, false),
    (0x0A01, 0x0A03, Script::Gurmukhi, true),
    (0x0A05, 0x0A0A, Script::Gurmukhi, true),
    (0x0A0F, 0x0A10, Script::Gurmukhi, true),
    (0x0A13, 0x0A28, Script::Gurmukhi, true),
    (0x0A2A, 0x0A30, Script::Gurmukhi, true),
    (0x0A32, 0x0A33, Script::Gurmukhi, true),
    (0x0A35, 0x0A36, Script::Gurmukhi, true),
    (0x0A38, 0x0A39, Script::Gurmukhi, true),
    (0x0A3C, 0x0A3C, Script::Gurmukhi, false),
    (0x0A3E, 0x0A42, Script::Gurmukhi, true),
    (0x0A47, 0x0A48, Script::Gurmukhi, true),
    (0x0A4B, 0x0A4C, Script::Gurmukhi, true),
    (0x0A4D, 0x0A4D, Script::Gurmukhi, false),
    (0x0A51, 0x0A51, Script::Gurmukhi, true),
    (0x0A59, 0x0A5C, Script::Gurmukhi, true),
    (0x0A5E, 0x0A5E, Script::Gurmukhi, true),
    (0x0A66, 0x0A6F, Script::Gurmukhi, false),
    (0x0A70, 0x0A75, Script::Gurmukhi, true),
    (0x0A76, 0x0A76, Script::Gurmukhi, false),
    (0x0A81, 0x0A83, Script::Gujarati, true),
    (0x0A85, 0x0A8D, Script::Gujarati, true),
    (0x0A8F, 0x0A91, Script::Gujarati, true),
    (0x0A93, 0x0AA8, Script::Gujarati, true),
    (0x0AAA, 0x0AB0, Script::Gujarati, true),
    (0x0AB2, 0x0AB3, Script::Gujarati, true),
    (0x0AB5, 0x0AB9, Script::Gujarati, true),
    (0x0ABC, 0x0ABC, Script::Gujarati, false),
    (0x0ABD, 0x0AC5, Script::Gujarati, true),
    (0x0AC7, 0x0AC9, Script::Gujarati, true),
    (0x0ACB, 0x0ACC, Script::Gujarati, true),
    (0x0ACD, 0x0ACD, Script::Gujarati, false),
    (0x0AD0, 0x0AD0, Script::Gujarati, true),
    (0x0AE0, 0x0AE3, Script::Gujarati, true),
    (0x0AE6, 0x0AF1, Script::Gujarati, false),
    (0x0AF9, 0x0AFC, Script::Gujarati, true),
    (0x0AFD, 0x0AFF, Script::Gujarati, false),
    (0x0B01, 0x0B03, Script::Odia, true),
    (0x0B05, 0x0B0C, Script::Odia, true),
    (0x0B0F, 0x0B10, Script::Odia, true),
    (0x0B13, 0x0B28, Script::Odia, true),
    (0x0B2A, 0x0B30, Script::Odia, true),
    (0x0B32, 0x0B33, Script::Odia, true),
    (0x0B35, 0x0B39, Script::Odia, true),
    (0x0B3C, 0x0B3C, Script::Odia, false),
    (0x0B3D, 0x0B44, Script::Odia, true),
    (0x0B47, 0x0B48, Script::Odia, true),
    (0x0B4B, 0x0B4C, Script::Odia, true),
    (0x0B4D, 0x0B4D, Script::Odia, false),
    (0x0B53, 0x0B55, Script::Odia, false),
    (0x0B56, 0x0B57, Script::Odia, true),
    (0x0B5C, 0x0B5D, Script::Odia, true),
    (0x0B5F, 0x0B63, Script::Odia, true),
    (0x0B66, 0x0B70, Script::Odia, false),
    (0x0B71, 0x0B71, Script::Odia, true),
    (0x0B72, 0x0B77, Script::Odia, false),
    (0x0B82, 0x0B83, Script::Tamil, true),
    (0x0B85, 0x0B8A, Script::Tamil, true),
    (0x0B8E, 0x0B90, Script::Tamil, true),
    (0x0B92, 0x0B95, Script::Tamil, true),
    (0x0B99, 0x0B9A, Script::Tamil, true),
    (0x0B9C, 0x0B9C, Script::Tamil, true),
    (0x0B9E, 0x0B9F, Script::Tamil, true),
    (0x0BA3, 0x0BA4, Script::Tamil, true),
    (0x0BA8, 0x0BAA, Script::Tamil, true),
    (0x0BAE, 0x0BB9, Script::Tamil, true),
    (0x0BBE, 0x0BC2, Script::Tamil, true),
    (0x0BC6, 0x0BC8, Script::Tamil, true),
    (0x0BCA, 0x0BCC, Script::Tamil, true),
    (0x0BCD, 0x0BCD, Script::Tamil, false),
    (0x0BD0, 0x0BD0, Script::Tamil, true),
    (0x0BD7, 0x0BD7, Script::Tamil, true),
    (0x0BE6, 0x0BFA, Script::Tamil, false),
    (0x0C00, 0x0C0C, Script::Telugu, true),
    (0x0C0E, 0x0C10, Script::Telugu, true),
    (0x0C12, 0x0C28, Script::Telugu, true),
    (0x0C2A, 0x0C39, Script::Telugu, true),
    (0x0C3C, 0x0C3C, Script::Telugu, false),
    (0x0C3D, 0x0C44, Script::Telugu, true),
    (0x0C46, 0x0C48, Script::Telugu, true),
    (0x0C4A, 0x0C4C, Script::Telugu, true),
    (0x0C4D, 0x0C4D, Script::Telugu, false),
    (0x0C55, 0x0C56, Script::Telugu, true),
    (0x0C58, 0x0C5A, Script::Telugu, true),
    (0x0C5C, 0x0C5D, Script::Telugu, true),
    (0x0C60, 0x0C63, Script::Telugu, true),
    (0x0C66, 0x0C6F, Script::Telugu, false),
    (0x0C77, 0x0C7F, Script::Telugu, false),
    (0x0C80, 0x0C83, Script::Kannada, true),
    (0x0C84, 0x0C84, Script::Kannada, false),
    (0x0C85, 0x0C8C, Script::Kannada, true),
    (0x0C8E, 0x0C90, Script::Kannada, true),
    (0x0C92, 0x0CA8, Script::Kannada, true),
    (0x0CAA, 0x0CB3, Script::Kannada, true),
    (0x0CB5, 0x0CB9, Script::Kannada, true),
    (0x0CBC, 0x0CBC, Script::Kannada, false),
    (0x0CBD, 0x0CC4, Script::Kannada, true),
    (0x0CC6, 0x0CC8, Script::Kannada, true),
    (0x0CCA, 0x0CCC, Script::Kannada, true),
    (0x0CCD, 0x0CCD, Script::Kannada, false),
    (0x0CD5, 0x0CD6, Script::Kannada, true),
    (0x0CDC, 0x0CDE, Script::Kannada, true),
    (0x0CE0, 0x0CE3, Script::Kannada, true),
    (0x0CE6, 0x0CEF, Script::Kannada, false),
    (0x0CF1, 0x0CF3, Script::Kannada, true),
    (0x0D00, 0x0D0C, Script::Malayalam, true),
    (0x0D0E, 0x0D10, Script::Malayalam, true),
    (0x0D12, 0x0D3A, Script::Malayalam, true),
    (0x0D3B, 0x0D3C, Script::Malayalam, false),
    (0x0D3D, 0x0D44, Script::Malayalam, true),
    (0x0D46, 0x0D48, Script::Malayalam, true),
    (0x0D4A, 0x0D4C, Script::Malayalam, true),
    (0x0D4D, 0x0D4D, Script::Malayalam, false),
    (0x0D4E, 0x0D4E, Script::Malayalam, true),
    (0x0D4F, 0x0D4F, Script::Malayalam, false),
    (0x0D54, 0x0D57, Script::Malayalam, true),
    (0x0D58, 0x0D5E, Script::Malayalam, false),
    (0x0D5F, 0x0D63, Script::Malayalam, true),
    (0x0D66, 0x0D79, Script::Malayalam, false),
    (0x0D7A, 0x0D7F, Script::Malayalam, true),
    (0xA8E0, 0xA8F1, Script::Devanagari, false),
    (0xA8F2, 0xA8F7, Script::Devanagari, true),
    (0xA8F8, 0xA8FA, Script::Devanagari, false),
    (0xA8FB, 0xA8FB, Script::Devanagari, true),
    (0xA8FC, 0xA8FC, Script::Devanagari, false),
    (0xA8FD, 0xA8FF, Script::Devanagari, true),
    (0xFB50, 0xFBB1, Script::Arabic, true),
    (0xFBB2, 0xFBD2, Script::Arabic, false),
    (0xFBD3, 0xFD3D, Script::Arabic, true),
    (0xFD40, 0xFD4F, Script::Arabic, false),
    (0xFD50, 0xFD8F, Script::Arabic, true),
    (0xFD90, 0xFD91, Script::Arabic, false),
    (0xFD92, 0xFDC7, Script::Arabic, true),
    (0xFDC8, 0xFDCF, Script::Arabic, false),
    (0xFDF0, 0xFDFB, Script::Arabic, true),
    (0xFDFC, 0xFDFF, Script::Arabic, false),
    (0xFE70, 0xFE74, Script::Arabic, true),
    (0xFE76, 0xFEFC, Script::Arabic, true),
    (0x10E60, 0x10E7E, Script::Arabic, false),
    (0x10EC2, 0x10EC7, Script::Arabic, true),
    (0x10EC9, 0x10ECA, Script::Arabic, false),
    (0x10ECB, 0x10ECD, Script::Arabic, true),
    (0x10ECE, 0x10ED8, Script::Arabic, false),
    (0x10ED9, 0x10EEE, Script::Arabic, true),
    (0x10EF0, 0x10EF2, Script::Arabic, false),
    (0x10EF3, 0x10EF3, Script::Arabic, true),
    (0x10EF4, 0x10EF4, Script::Arabic, false),
    (0x10EF5, 0x10EF5, Script::Arabic, true),
    (0x10EF6, 0x10EF6, Script::Arabic, false),
    (0x10EF7, 0x10EF8, Script::Arabic, true),
    (0x10EF9, 0x10EF9, Script::Arabic, false),
    (0x10EFA, 0x10EFC, Script::Arabic, true),
    (0x10EFD, 0x10EFF, Script::Arabic, false),
    (0x11B00, 0x11B09, Script::Devanagari, false),
    (0x11B0A, 0x11B0A, Script::Devanagari, true),
    (0x11DF0, 0x11DF1, Script::Bengali, true),
    (0x11FC0, 0x11FF1, Script::Tamil, false),
    (0x11FFF, 0x11FFF, Script::Tamil, false),
    (0x1EE00, 0x1EE03, Script::Arabic, true),
    (0x1EE05, 0x1EE1F, Script::Arabic, true),
    (0x1EE21, 0x1EE22, Script::Arabic, true),
    (0x1EE24, 0x1EE24, Script::Arabic, true),
    (0x1EE27, 0x1EE27, Script::Arabic, true),
    (0x1EE29, 0x1EE32, Script::Arabic, true),
    (0x1EE34, 0x1EE37, Script::Arabic, true),
    (0x1EE39, 0x1EE39, Script::Arabic, true),
    (0x1EE3B, 0x1EE3B, Script::Arabic, true),
    (0x1EE42, 0x1EE42, Script::Arabic, true),
    (0x1EE47, 0x1EE47, Script::Arabic, true),
    (0x1EE49, 0x1EE49, Script::Arabic, true),
    (0x1EE4B, 0x1EE4B, Script::Arabic, true),
    (0x1EE4D, 0x1EE4F, Script::Arabic, true),
    (0x1EE51, 0x1EE52, Script::Arabic, true),
    (0x1EE54, 0x1EE54, Script::Arabic, true),
    (0x1EE57, 0x1EE57, Script::Arabic, true),
    (0x1EE59, 0x1EE59, Script::Arabic, true),
    (0x1EE5B, 0x1EE5B, Script::Arabic, true),
    (0x1EE5D, 0x1EE5D, Script::Arabic, true),
    (0x1EE5F, 0x1EE5F, Script::Arabic, true),
    (0x1EE61, 0x1EE62, Script::Arabic, true),
    (0x1EE64, 0x1EE64, Script::Arabic, true),
    (0x1EE67, 0x1EE6A, Script::Arabic, true),
    (0x1EE6C, 0x1EE72, Script::Arabic, true),
    (0x1EE74, 0x1EE77, Script::Arabic, true),
    (0x1EE79, 0x1EE7C, Script::Arabic, true),
    (0x1EE7E, 0x1EE7E, Script::Arabic, true),
    (0x1EE80, 0x1EE89, Script::Arabic, true),
    (0x1EE8B, 0x1EE9B, Script::Arabic, true),
    (0x1EEA1, 0x1EEA3, Script::Arabic, true),
    (0x1EEA5, 0x1EEA9, Script::Arabic, true),
    (0x1EEAB, 0x1EEBB, Script::Arabic, true),
    (0x1EEF0, 0x1EEF1, Script::Arabic, false),
];

/// The script `c` belongs to, if it is one of the ten, and whether it is a
/// letter (`char::is_alphabetic`).
pub(super) fn lookup(c: char) -> Option<(Script, bool)> {
    let point = u32::from(c);
    let at = RANGES.partition_point(|&(_, last, _, _)| last < point);
    let &(first, _, script, letter) = RANGES.get(at)?;
    (first <= point).then_some((script, letter))
}

#[cfg(test)]
mod tests {
    use super::{RANGES, lookup};
    use crate::config::Script;

    /// `lookup` searches the table by bisection, which needs it sorted
    /// with each entry after the last code point of the one before.
    #[test]
    fn the_table_is_sorted_and_does_not_overlap() {
        for pair in RANGES.windows(2) {
            assert!(pair[0].0 <= pair[0].1, "{:04X}", pair[0].0);
            assert!(pair[0].1 < pair[1].0, "{:04X}", pair[1].0);
        }
        assert!(RANGES.last().is_some_and(|last| last.0 <= last.1));
    }

    /// The table is of the Unicode version of the toolchain. A newer one may
    /// add letters to these scripts outside its ranges, which no other test
    /// would notice: they would count only in the total of letters.
    #[test]
    fn the_table_is_of_the_unicode_version_of_the_toolchain() {
        assert_eq!(
            char::UNICODE_VERSION,
            (18, 0, 0),
            "the Unicode version of the toolchain differs from the one of the table; \
             make the table again (see the top of script_table.rs)"
        );
    }

    /// The flag of each entry is what `char::is_alphabetic` says for every
    /// code point of it. A toolchain with another Unicode version can make
    /// this fail: then the table has to be made again, see the top of this
    /// file.
    #[test]
    fn the_flag_of_every_entry_is_what_is_alphabetic_says() {
        for &(first, last, script, letter) in RANGES {
            for point in first..=last {
                let Some(c) = char::from_u32(point) else {
                    continue;
                };
                assert_eq!(
                    c.is_alphabetic(),
                    letter,
                    "U+{point:04X} of {script}: the Unicode version of the toolchain \
                     ({:?}) differs from the one of the table; make the table again \
                     (see the top of script_table.rs)",
                    char::UNICODE_VERSION,
                );
            }
        }
    }

    #[test]
    fn every_end_of_every_range_is_found_and_the_next_point_is_not_of_it() {
        for &(first, last, script, letter) in RANGES {
            for point in [first, last] {
                let found = char::from_u32(point).and_then(lookup);
                assert_eq!(found, Some((script, letter)), "{point:04X}");
            }
            let after = char::from_u32(last + 1).and_then(lookup);
            assert_ne!(after, Some((script, letter)), "{:04X}", last + 1);
        }
    }

    #[test]
    fn every_script_has_ranges() {
        for script in Script::ALL {
            assert!(
                RANGES.iter().any(|entry| entry.2 == script && entry.3),
                "{script}"
            );
        }
    }
}
