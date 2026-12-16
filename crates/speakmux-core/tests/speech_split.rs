//! Splitting text into pieces a text-to-speech target accepts.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::num::NonZeroUsize;

use speakmux_core::speech::split;

/// Spaces that join the words on either side, so they are never a break.
const NO_BREAK: [char; 3] = ['\u{00A0}', '\u{2007}', '\u{202F}'];

/// Characters that belong to the character before them: combining marks of
/// Devanagari, Gujarati and Latin, joiners, variation selectors, emoji
/// modifiers and tags.
const CONTINUES: [(char, char); 22] = [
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
    ('\u{1F3FB}', '\u{1F3FF}'),
    ('\u{E0020}', '\u{E007F}'),
];

/// Characters that join the character after them: viramas and joiners.
const JOINS_NEXT: [char; 4] = ['\u{094D}', '\u{0ACD}', '\u{200C}', '\u{200D}'];

/// Characters that close a quotation or a bracket.
const CLOSERS: [char; 11] = [
    '"', '\'', ')', ']', '}', '\u{201D}', '\u{2019}', '\u{00BB}', '\u{203A}', '\u{300D}',
    '\u{300F}',
];

const VARIATION_SELECTORS_SUPPLEMENT: (char, char) = ('\u{E0100}', '\u{E01EF}');

fn continues(c: char) -> bool {
    let (low, high) = VARIATION_SELECTORS_SUPPLEMENT;
    (low..=high).contains(&c)
        || CONTINUES
            .iter()
            .any(|&(low, high)| (low..=high).contains(&c))
}

fn is_break_space(c: char) -> bool {
    c.is_whitespace() && !NO_BREAK.contains(&c)
}

fn trimmed(text: &str) -> &str {
    text.trim_matches(is_break_space)
}

/// Whether a cut at byte `at` of `text` parts a letter or a symbol sequence.
fn parts_a_letter(text: &str, at: usize) -> bool {
    text[at..].chars().next().is_some_and(continues)
        || text[..at]
            .chars()
            .next_back()
            .is_some_and(|c| JOINS_NEXT.contains(&c))
}

fn limit(max_chars: usize) -> NonZeroUsize {
    NonZeroUsize::new(max_chars).unwrap()
}

/// Checks what holds for every split: no piece is empty, none is over the
/// limit, none starts or ends with a space that breaks, and the pieces are
/// the text in order with only such spaces between them and around them.
fn assert_sound(text: &str, max_chars: usize, pieces: &[&str]) {
    let base = text.as_ptr() as usize;
    let mut at = 0;
    for piece in pieces {
        assert!(!piece.is_empty(), "an empty piece of {text:?}");
        assert!(
            piece.chars().count() <= max_chars,
            "{piece:?} is over {max_chars} in {text:?}"
        );
        assert_eq!(trimmed(piece), *piece, "{piece:?} of {text:?}");
        let start = piece.as_ptr() as usize - base;
        assert!(start >= at, "pieces out of order in {text:?}");
        assert!(
            trimmed(&text[at..start]).is_empty(),
            "text lost in {text:?}"
        );
        at = start + piece.len();
    }
    assert!(
        trimmed(&text[at..]).is_empty(),
        "text lost at the end of {text:?}"
    );
}

/// Checks that no cut made at the limit parts a letter, unless every cut
/// within the limit would have.
fn assert_letters_whole(text: &str, max_chars: usize, pieces: &[&str]) {
    let base = text.as_ptr() as usize;
    for pair in pieces.windows(2) {
        let start = pair[0].as_ptr() as usize - base;
        let cut = start + pair[0].len();
        let contiguous = pair[1].as_ptr() as usize - base == cut;
        let after_danda = pair[0]
            .trim_end_matches(CLOSERS)
            .ends_with(['\u{0964}', '\u{0965}']);
        if !contiguous || after_danda || !parts_a_letter(text, cut) {
            continue;
        }
        let rest = &text[start..];
        let forced = pair[0].chars().count() == max_chars
            && rest
                .char_indices()
                .skip(1)
                .take(max_chars)
                .all(|(at, _)| parts_a_letter(rest, at));
        assert!(
            forced,
            "{:?} | {:?} parts a letter in {text:?}",
            pair[0], pair[1]
        );
    }
}

fn split_sound(text: &str, max_chars: usize) -> Vec<&str> {
    let pieces = split(text, limit(max_chars));
    assert_sound(text, max_chars, &pieces);
    assert_letters_whole(text, max_chars, &pieces);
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
fn a_danda_is_a_sentence_end_with_no_space_after_it() {
    assert_eq!(
        split_sound("वह आया।वह गया।फिर आया।", 8),
        ["वह आया।", "वह गया।", "फिर आया।"]
    );
    assert_eq!(split_sound("एक॥दो तीन", 6), ["एक॥", "दो तीन"]);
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
fn a_no_break_space_is_not_a_break() {
    assert_eq!(
        split_sound("go 10\u{A0}km now", 7),
        ["go", "10\u{A0}km", "now"]
    );
    assert_eq!(
        split_sound("9\u{2007}000 left", 6),
        ["9\u{2007}000", "left"]
    );
    assert_eq!(
        split_sound("a\u{202F}b\u{202F}c", 3),
        ["a\u{202F}b", "\u{202F}c"]
    );
    assert_eq!(split_sound("\u{A0}hi \u{202F}", 10), ["\u{A0}hi \u{202F}"]);
    assert_eq!(
        split_sound("Wait.\u{A0}Then go", 8),
        ["Wait.\u{A0}Th", "en go"]
    );
}

#[test]
fn a_word_longer_than_the_limit_breaks_at_the_limit() {
    let pieces = split_sound("abcdefghij xy", 4);

    assert_eq!(pieces, ["abcd", "efgh", "ij", "xy"]);
}

#[test]
fn a_cut_at_the_limit_never_ends_with_a_virama() {
    for max_chars in 3..=5 {
        let pieces = split_sound("क्षक्ष", max_chars);

        assert_eq!(pieces, ["क्ष", "क्ष"], "{max_chars}");
    }
    for max_chars in 3..=8 {
        for piece in split_sound("ક્ષત્રિય ક્ષ", max_chars) {
            assert!(!piece.ends_with('\u{0ACD}'), "{piece:?} at {max_chars}");
        }
    }
}

#[test]
fn a_cut_at_the_limit_never_parts_a_vowel_sign_from_its_letter() {
    assert_eq!(split_sound("किताबें", 3), ["कि", "ता", "बें"]);
    for max_chars in 4..=9 {
        for piece in split_sound("विद्यालयोंमें", max_chars) {
            assert!(!piece.starts_with(continues), "{piece:?} at {max_chars}");
        }
    }
}

#[test]
fn a_cut_at_the_limit_keeps_an_emoji_sequence_whole_when_it_fits() {
    let family = "👨\u{200D}👩\u{200D}👧";
    let text = format!("{family}{family}");
    for max_chars in 5..=9 {
        assert_eq!(
            split_sound(&text, max_chars),
            [family, family],
            "{max_chars}"
        );
    }
    let thumbs = "👍🏽👍🏽👍🏽";
    assert_eq!(split_sound(thumbs, 3), ["👍🏽", "👍🏽", "👍🏽"]);
    let flag = "🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}";
    assert_eq!(split_sound(&format!("{flag}{flag}"), 9), [flag, flag]);
    let heart = "❤\u{FE0F}";
    assert_eq!(
        split_sound(&format!("{heart}{heart}{heart}"), 3),
        [heart, heart, heart]
    );
}

#[test]
fn a_sequence_longer_than_the_limit_is_cut_at_the_limit() {
    let family = "👨\u{200D}👩\u{200D}👧";
    let families = format!("{family}{family}");
    assert_eq!(split_sound(&families, 4).concat(), families);

    assert_eq!(split_sound("क्षक्ष", 2), ["क्", "ष", "क्", "ष"]);

    let marked = format!("a{}", "\u{0301}".repeat(20));
    let pieces = split_sound(&marked, 5);
    assert_eq!(pieces.len(), 5);
    assert!(pieces.iter().all(|piece| piece.chars().count() <= 5));
    assert_eq!(pieces.concat(), marked);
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
        for max_chars in [1, 5] {
            assert!(
                split(text, limit(max_chars)).is_empty(),
                "{text:?} {max_chars}"
            );
        }
    }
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
        "a",
        "b",
        "Z",
        " ",
        " ",
        "  ",
        ".",
        "!",
        "?",
        "।",
        "॥",
        "\n",
        "\r\n",
        "\t",
        "\"",
        ")",
        "”",
        "क",
        "ि",
        "्",
        "ष",
        "ं",
        "ગ",
        "ુ",
        "્",
        "ત",
        "\u{0ABC}",
        "3.1",
        "e.g.",
        "😀",
        "\u{A0}",
        "\u{202F}",
        "e\u{0301}",
        "\u{200D}",
        "\u{200C}",
        "\u{FE0F}",
        "👍🏽",
        "👨\u{200D}👩\u{200D}👧",
        "🏴\u{E0067}\u{E0062}\u{E007F}",
        "\u{1F3FB}",
        "क्ष",
        "किताबें",
    ];
    let mut random = Lcg(0x5eed);
    for _ in 0..3_000 {
        let length = random.next(60);
        let text: String = (0..length)
            .map(|_| alphabet[random.next(alphabet.len())])
            .collect();
        for max_chars in 1..13 {
            split_sound(&text, max_chars);
        }
    }
}
