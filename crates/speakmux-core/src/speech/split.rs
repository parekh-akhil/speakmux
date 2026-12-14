//! Splits text too long for one text-to-speech call into pieces.

/// Characters that end a sentence. A line break is one too, and is checked
/// separately because it needs nothing after it.
const SENTENCE_ENDS: [char; 5] = ['.', '!', '?', '\u{0964}', '\u{0965}'];

/// Characters that close a quotation or a bracket. Ones that follow a
/// sentence end stay with its sentence.
const CLOSERS: [char; 11] = [
    '"', '\'', ')', ']', '}', '\u{201D}', '\u{2019}', '\u{00BB}', '\u{203A}', '\u{300D}',
    '\u{300F}',
];

/// Splits `text` into pieces of at most `max_chars` characters (`char`s, not
/// bytes), in order.
///
/// Each piece ends at the last break that keeps it within the limit, in this
/// order of preference:
///
/// 1. after a sentence end: `.`, `!`, `?`, `।` (danda) or `॥` (double danda)
///    followed by whitespace, or a line break. Closing quotes and brackets
///    right after the sentence end stay with the piece, as in `"Stop."`. A
///    sentence-end character followed by anything but whitespace, as in
///    `3.14` or `e.g.x`, is not a sentence end.
/// 2. at whitespace;
/// 3. at the limit itself, inside a word. A character is never cut, but a
///    letter and a combining mark after it can be parted.
///
/// Whitespace at a break, at the start and at the end of `text` is dropped,
/// so no piece starts or ends with whitespace and no piece is empty.
/// Whitespace inside a piece is kept as it is. Text that is empty or only
/// whitespace gives no pieces.
///
/// `max_chars` of `0` means no limit: the trimmed text is one piece.
///
/// The pieces borrow from `text`: dropping whitespace at a break only moves
/// where a piece starts or ends, so no piece needs a copy.
pub fn split(text: &str, max_chars: usize) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let limit = match rest.char_indices().nth(max_chars) {
            Some((limit, _)) if max_chars > 0 => limit,
            _ => {
                pieces.push(rest);
                break;
            }
        };
        let cut = sentence_break(rest, limit)
            .or_else(|| space_break(rest, limit))
            .unwrap_or(limit);
        pieces.push(rest[..cut].trim_end());
        rest = rest[cut..].trim_start();
    }
    pieces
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
            if !SENTENCE_ENDS.contains(&c) {
                return None;
            }
            let after = at + c.len_utf8();
            let closed = window[after..]
                .find(|next: char| !CLOSERS.contains(&next))
                .map_or(window.len(), |skip| after + skip);
            let next = rest[closed..].chars().next();
            next.is_none_or(char::is_whitespace).then_some(closed)
        })
        .find(|&cut| cut > 0)
}

/// The byte index of the last whitespace in `rest` at or before `limit`,
/// other than at its start.
fn space_break(rest: &str, limit: usize) -> Option<usize> {
    let window = &rest[..limit];
    if rest[limit..].starts_with(char::is_whitespace) {
        return Some(limit);
    }
    window
        .char_indices()
        .rev()
        .find(|&(at, c)| at > 0 && c.is_whitespace())
        .map(|(at, _)| at)
}
