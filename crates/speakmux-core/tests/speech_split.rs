//! Splitting text into pieces a text-to-speech target accepts.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::speech::split;

/// Checks what holds for every split: no piece is empty, none is over the
/// limit, none starts or ends with whitespace, and the pieces are the text in
/// order with only whitespace between them and around them.
fn assert_sound(text: &str, max_chars: usize, pieces: &[&str]) {
    let base = text.as_ptr() as usize;
    let mut at = 0;
    for piece in pieces {
        assert!(!piece.is_empty(), "an empty piece of {text:?}");
        if max_chars > 0 {
            assert!(
                piece.chars().count() <= max_chars,
                "{piece:?} is over {max_chars} in {text:?}"
            );
        }
        assert_eq!(piece.trim(), *piece, "{piece:?} of {text:?}");
        let start = piece.as_ptr() as usize - base;
        assert!(start >= at, "pieces out of order in {text:?}");
        assert!(text[at..start].trim().is_empty(), "text lost in {text:?}");
        at = start + piece.len();
    }
    assert!(
        text[at..].trim().is_empty(),
        "text lost at the end of {text:?}"
    );
}

fn split_sound(text: &str, max_chars: usize) -> Vec<&str> {
    let pieces = split(text, max_chars);
    assert_sound(text, max_chars, &pieces);
    pieces
}

#[test]
fn english_breaks_at_the_last_sentence_end_within_the_limit() {
    let text = "One two. Three four! Five six? Seven.";

    assert_eq!(
        split_sound(text, 20),
        ["One two. Three four!", "Five six? Seven."]
    );
    assert_eq!(
        split_sound(text, 12),
        ["One two.", "Three four!", "Five six?", "Seven."]
    );
}

#[test]
fn hindi_breaks_at_danda_and_double_danda() {
    let text = "मैं घर जा रहा हूँ। तुम कहाँ हो॥ फिर मिलेंगे।";

    let pieces = split_sound(text, 20);

    assert_eq!(pieces, ["मैं घर जा रहा हूँ।", "तुम कहाँ हो॥", "फिर मिलेंगे।"]);
}

#[test]
fn gujarati_counts_characters_not_bytes() {
    let text = "આજે હવામાન સારું છે. ચાલો બહાર જઈએ.";
    let first = "આજે હવામાન સારું છે.";
    assert!(first.len() > 2 * first.chars().count());

    let pieces = split_sound(text, first.chars().count());

    assert_eq!(pieces, [first, "ચાલો બહાર જઈએ."]);
}

#[test]
fn text_with_no_sentence_end_breaks_at_the_last_space() {
    let pieces = split_sound("alpha beta gamma delta", 12);

    assert_eq!(pieces, ["alpha beta", "gamma delta"]);
}

#[test]
fn a_word_longer_than_the_limit_breaks_at_the_limit() {
    let pieces = split_sound("abcdefghij xy", 4);

    assert_eq!(pieces, ["abcd", "efgh", "ij", "xy"]);
}

#[test]
fn a_line_break_is_a_sentence_end() {
    let pieces = split_sound("first line\nsecond line here", 20);

    assert_eq!(pieces, ["first line", "second line here"]);
}

#[test]
fn a_carriage_return_and_line_feed_is_one_break() {
    let pieces = split_sound("first line\r\nsecond line here", 20);

    assert_eq!(pieces, ["first line", "second line here"]);
}

#[test]
fn leading_and_trailing_spaces_are_trimmed() {
    assert_eq!(split_sound("   Hello there.   ", 40), ["Hello there."]);
    assert_eq!(split_sound("  One.  Two.  ", 5), ["One.", "Two."]);
}

#[test]
fn text_of_exactly_the_limit_is_one_piece() {
    let text = "Exactly twenty chars";
    assert_eq!(text.chars().count(), 20);

    assert_eq!(split_sound(text, 20), [text]);
}

#[test]
fn text_one_character_over_the_limit_is_two_pieces() {
    let text = "Exactly twenty chars!";

    assert_eq!(split_sound(text, 20), ["Exactly twenty", "chars!"]);
}

#[test]
fn a_closing_quote_or_bracket_stays_with_its_sentence() {
    assert_eq!(
        split_sound("He said \"Stop.\" Then he left.", 20),
        ["He said \"Stop.\"", "Then he left."]
    );
    assert_eq!(
        split_sound("(It was late.) We went home.", 16),
        ["(It was late.)", "We went home."]
    );
}

#[test]
fn a_full_stop_inside_a_word_or_number_is_not_a_sentence_end() {
    assert_eq!(
        split_sound("Pi is 3.14 or so and more", 16),
        ["Pi is 3.14 or so", "and more"]
    );
}

#[test]
fn empty_and_whitespace_only_text_has_no_pieces() {
    for text in ["", " ", "\n\n", " \t \r\n "] {
        for max_chars in [0, 1, 5] {
            assert!(split(text, max_chars).is_empty(), "{text:?} {max_chars}");
        }
    }
}

#[test]
fn a_limit_of_zero_means_no_limit() {
    let text = "  A long text. With sentences! Many of them.  ";

    assert_eq!(split_sound(text, 0), [text.trim()]);
}

#[test]
fn a_limit_of_one_gives_single_characters() {
    assert_eq!(split_sound("ab c।", 1), ["a", "b", "c", "।"]);
}

/// A small fixed-seed generator, so the generated texts are the same on every
/// run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % below
    }
}

#[test]
fn generated_texts_split_soundly_for_every_limit() {
    let alphabet = [
        "a", "b", "Z", " ", " ", "  ", ".", "!", "?", "।", "॥", "\n", "\r\n", "\t", "\"", ")", "”",
        "क", "ि", "ગ", "ુ", "3.1", "e.g.", "😀",
    ];
    let mut random = Lcg(0x5eed);
    for _ in 0..2_000 {
        let length = random.next(60);
        let text: String = (0..length)
            .map(|_| alphabet[random.next(alphabet.len())])
            .collect();
        for max_chars in 0..12 {
            split_sound(&text, max_chars);
        }
    }
}
