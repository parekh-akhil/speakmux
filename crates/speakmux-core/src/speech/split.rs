//! Splits text too long for one text-to-speech call into pieces.

use std::num::NonZeroUsize;

/// Characters that end a sentence when whitespace follows them. A line break
/// is one too, and is checked separately because it needs nothing after it.
const SENTENCE_ENDS: [char; 3] = ['.', '!', '?'];

/// The danda and double danda of Devanagari and Gujarati. They end a sentence
/// whatever follows, since they never occur inside a number or an
/// abbreviation.
const DANDAS: [char; 2] = ['\u{0964}', '\u{0965}'];

/// Characters that close a quotation or a bracket. Ones that follow a
/// sentence end stay with its sentence.
const CLOSERS: [char; 11] = [
    '"', '\'', ')', ']', '}', '\u{201D}', '\u{2019}', '\u{00BB}', '\u{203A}', '\u{300D}',
    '\u{300F}',
];

/// Spaces that keep the words on either side together, as in `10 km`: the
/// no-break space, the figure space and the narrow no-break space. They are
/// never a break and never dropped.
const NO_BREAK_SPACES: [char; 3] = ['\u{00A0}', '\u{2007}', '\u{202F}'];

/// Ranges of characters that belong to the character before them, so a cut
/// never falls just before one:
///
/// - Devanagari signs: `U+0900–0903`, `U+093A–093C`, `U+093E–094F`,
///   `U+0951–0957`, `U+0962–0963` and the extended signs `U+A8E0–A8F1`;
/// - Gujarati signs: `U+0A81–0A83`, `U+0ABC`, `U+0ABE–0AC5`, `U+0AC7–0AC9`,
///   `U+0ACB–0ACD`, `U+0AE2–0AE3`, `U+0AFA–0AFF`;
/// - combining marks for Latin and other scripts: `U+0300–036F`,
///   `U+1AB0–1AFF`, `U+1DC0–1DFF`, `U+20D0–20FF`, `U+FE20–FE2F`;
/// - the zero-width non-joiner and joiner `U+200C–200D`;
/// - variation selectors `U+FE00–FE0F` and `U+E0100–E01EF`;
/// - emoji skin-tone modifiers `U+1F3FB–1F3FF`;
/// - tag characters `U+E0020–E007F`, as in subdivision flags.
const CONTINUING: [(char, char); 23] = [
    ('\u{0900}', '\u{0903}'),
    ('\u{093A}', '\u{093C}'),
    ('\u{093E}', '\u{094F}'),
    ('\u{0951}', '\u{0957}'),
    ('\u{0962}', '\u{0963}'),
    ('\u{A8E0}', '\u{A8F1}'),
    ('\u{0A81}', '\u{0A83}'),
    ('\u{0ABC}', '\u{0ABC}'),
    ('\u{0ABE}', '\u{0AC5}'),
    ('\u{0AC7}', '\u{0AC9}'),
    ('\u{0ACB}', '\u{0ACD}'),
    ('\u{0AE2}', '\u{0AE3}'),
    ('\u{0AFA}', '\u{0AFF}'),
    ('\u{0300}', '\u{036F}'),
    ('\u{1AB0}', '\u{1AFF}'),
    ('\u{1DC0}', '\u{1DFF}'),
    ('\u{20D0}', '\u{20FF}'),
    ('\u{FE20}', '\u{FE2F}'),
    ('\u{200C}', '\u{200D}'),
    ('\u{FE00}', '\u{FE0F}'),
    ('\u{E0100}', '\u{E01EF}'),
    ('\u{1F3FB}', '\u{1F3FF}'),
    ('\u{E0020}', '\u{E007F}'),
];

/// Characters that bind the character after them, so a cut never falls just
/// after one: the Devanagari and Gujarati viramas and the zero-width
/// non-joiner and joiner.
const BINDING: [char; 4] = ['\u{094D}', '\u{0ACD}', '\u{200C}', '\u{200D}'];

/// Splits `text` into pieces of at most `max_chars` characters (`char`s, not
/// bytes), in order.
///
/// Each piece ends at the last break that keeps it within the limit, in this
/// order of preference:
///
/// 1. after a sentence end: `.`, `!` or `?` followed by whitespace, `।`
///    (danda) or `॥` (double danda) followed by anything, or a line break.
///    Closing quotes and brackets right after the sentence end stay with the
///    piece, as in `"Stop."`. A `.`, `!` or `?` followed by anything but
///    whitespace, as in `3.14` or `e.g.x`, is not a sentence end.
/// 2. at whitespace;
/// 3. at the limit itself, inside a word. The cut moves back so that it does
///    not part a letter from a combining mark, vowel sign, joiner, variation
///    selector, emoji modifier or tag after it, nor a virama or joiner from
///    the letter after it. When no such place is left in the piece, the cut
///    stays at the limit. A character is never cut.
///
/// The no-break spaces U+00A0, U+2007 and U+202F are not whitespace here:
/// they are never a break and never dropped, so `10 km` stays together.
///
/// Whitespace at a break, at the start and at the end of `text` is dropped,
/// so no piece starts or ends with whitespace and no piece is empty.
/// Whitespace inside a piece is kept as it is. Text that is empty or only
/// whitespace gives no pieces.
///
/// The pieces borrow from `text`: dropping whitespace at a break only moves
/// where a piece starts or ends, so no piece needs a copy.
pub fn split(text: &str, max_chars: NonZeroUsize) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut rest = text.trim_matches(is_break_space);
    while !rest.is_empty() {
        let Some((limit, _)) = rest.char_indices().nth(max_chars.get()) else {
            pieces.push(rest);
            break;
        };
        let cut = sentence_break(rest, limit)
            .or_else(|| space_break(rest, limit))
            .unwrap_or_else(|| letter_break(rest, limit));
        pieces.push(rest[..cut].trim_end_matches(is_break_space));
        rest = rest[cut..].trim_start_matches(is_break_space);
    }
    pieces
}

/// Whether `c` is whitespace a piece may break at.
fn is_break_space(c: char) -> bool {
    c.is_whitespace() && !NO_BREAK_SPACES.contains(&c)
}

/// The byte index just after the last sentence end, with its closers, that
/// lies within the first `limit` bytes of `rest`.
fn sentence_break(rest: &str, limit: usize) -> Option<usize> {
    let window = &rest[..limit];
    window
        .char_indices()
        .rev()
        .filter_map(|(at, c)| {
            if c == '\n' || c == '\r' {
                return Some(at);
            }
            let danda = DANDAS.contains(&c);
            if !danda && !SENTENCE_ENDS.contains(&c) {
                return None;
            }
            let after = at + c.len_utf8();
            let closed = window[after..]
                .find(|next: char| !CLOSERS.contains(&next))
                .map_or(window.len(), |skip| after + skip);
            let next = rest[closed..].chars().next();
            (danda || next.is_none_or(is_break_space)).then_some(closed)
        })
        .find(|&cut| cut > 0)
}

/// The byte index of the last whitespace in `rest` at or before `limit`,
/// other than at its start.
fn space_break(rest: &str, limit: usize) -> Option<usize> {
    let window = &rest[..limit];
    if rest[limit..].starts_with(is_break_space) {
        return Some(limit);
    }
    window
        .char_indices()
        .rev()
        .find(|&(at, c)| at > 0 && is_break_space(c))
        .map(|(at, _)| at)
}

/// The byte index of the last place at or before `limit` that parts no
/// letter, or `limit` when every place before it would leave an empty piece.
fn letter_break(rest: &str, limit: usize) -> usize {
    let mut cut = limit;
    while parts_a_letter(rest, cut) {
        match rest[..cut].chars().next_back() {
            Some(before) if cut > before.len_utf8() => cut -= before.len_utf8(),
            _ => return limit,
        }
    }
    cut
}

/// Whether a cut at byte `at` of `text` parts a letter or a symbol sequence.
fn parts_a_letter(text: &str, at: usize) -> bool {
    let after = text[at..].chars().next().is_some_and(is_continuing);
    let before = text[..at]
        .chars()
        .next_back()
        .is_some_and(|c| BINDING.contains(&c));
    after || before
}

fn is_continuing(c: char) -> bool {
    CONTINUING
        .iter()
        .any(|&(first, last)| (first..=last).contains(&c))
}
