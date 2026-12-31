//! Text to the signs of sounds Paradee reads, for Hindi, French and Spanish,
//! and for the English words the dictionaries of misaki lack.
//!
//! This is `paradee/g2p.py` of [Paradee], version 1.3.1, in Rust: a small model
//! that reads one word at a time, the words it gets wrong with the most common
//! ones, and the pieces of numbers. It gives what eSpeak NG gives, on which
//! Paradee was trained, without that program, which is under the GPL.
//!
//! [Paradee]: https://github.com/sahilmahendrakar/paradee

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use flate2::read::GzDecoder;
use ort::environment::Environment;
use regex::Regex;
use serde::Deserialize;

use super::numbers::{Counting, Pieces, said};
use super::runtime::{Graph, tensor};
use crate::engine::EngineError;

/// The most letters the model reads of a word.
const LONGEST_WORD: usize = 60;

/// The signs the model gives for each letter, at most.
const STEPS: usize = 3;

/// The longest row of digits that is one number. A longer one is read digit by
/// digit.
const LONGEST_NUMBER: usize = 9;

/// In place of the letter before or after a word: a pause.
const PAUSE: char = '#';

/// Characters without width, which nobody hears.
const NO_WIDTH: [char; 4] = ['\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}'];

/// A language the model reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tongue {
    AmericanEnglish,
    BritishEnglish,
    Hindi,
    French,
    Spanish,
}

impl Tongue {
    /// Its name in the word lists and for the model.
    fn code(self) -> &'static str {
        match self {
            Self::AmericanEnglish => "en-us",
            Self::BritishEnglish => "en-gb",
            Self::Hindi => "hi",
            Self::French => "fr",
            Self::Spanish => "es",
        }
    }

    /// How it counts. misaki reads the numbers of English.
    fn counting(self) -> Option<Counting> {
        match self {
            Self::AmericanEnglish | Self::BritishEnglish => None,
            Self::Hindi => Some(Counting::Hindi),
            Self::French => Some(Counting::French),
            Self::Spanish => Some(Counting::Spanish),
        }
    }

    /// What `%` is read as.
    fn percent(self) -> &'static str {
        match self {
            Self::AmericanEnglish | Self::BritishEnglish => "percent",
            Self::Hindi => "प्रतिशत",
            Self::French => "pour cent",
            Self::Spanish => "por ciento",
        }
    }
}

/// The word lists, as they are in the file.
#[derive(Deserialize)]
struct Lists {
    vocab: Signs,
    numbers: HashMap<String, Pieces>,
    lexicon: HashMap<String, Words>,
}

/// What the numbers the model reads and writes stand for.
#[derive(Deserialize)]
struct Signs {
    #[serde(rename = "in")]
    read: Vec<String>,
    #[serde(rename = "out")]
    written: Vec<String>,
}

#[derive(Default, Deserialize)]
struct Words {
    /// The sounds of a word.
    #[serde(rename = "w")]
    plain: HashMap<String, String>,
    /// The sounds of a word between two letters: `word⇥before⇥after`.
    #[serde(rename = "c")]
    between: HashMap<String, String>,
}

/// A word with the last letter before it and the first one after it.
struct Word<'a> {
    text: &'a str,
    before: char,
    after: char,
}

/// A piece of a text without a space in it.
struct Chunk<'a> {
    /// The marks before the word.
    lead: &'a str,
    /// The word. It is empty when the piece has no letter and no digit, and
    /// the marks are then all in `lead`.
    core: &'a str,
    /// The marks after it.
    trail: &'a str,
}

/// The sounds of the words of every language Paradee speaks.
pub(super) struct Sounds {
    graph: Graph,
    /// The number of each letter the model reads.
    letters: HashMap<String, i64>,
    unknown: i64,
    written: Vec<String>,
    numbers: HashMap<String, Pieces>,
    lexicon: HashMap<String, Words>,
    /// A mark, sign or space.
    mark: Regex,
}

impl Sounds {
    /// Opens the model at `graph` with the lists at `lists`.
    pub(super) fn open(
        environment: &Environment,
        graph: &Path,
        lists: &Path,
        threads: u16,
    ) -> Result<Self, EngineError> {
        let file = File::open(lists).map_err(|_| EngineError::FileMissing(lists.to_owned()))?;
        let lists: Lists = serde_json::from_reader(BufReader::new(GzDecoder::new(file)))
            .map_err(|_| EngineError::NotOpened)?;
        let letters: HashMap<String, i64> = lists.vocab.read.into_iter().zip(0..).collect();
        Ok(Self {
            graph: Graph::open(environment, graph, threads)?,
            unknown: *letters.get("<unk>").ok_or(EngineError::NotOpened)?,
            letters,
            written: lists.vocab.written,
            numbers: lists.numbers,
            lexicon: lists.lexicon,
            mark: Regex::new(r"^[\p{P}\p{S}\p{Z}]$").map_err(|_| EngineError::NotOpened)?,
        })
    }

    /// The sounds of one sentence of Hindi, French or Spanish, with a space
    /// between words and the marks kept.
    pub(super) fn sentence(&self, text: &str, tongue: Tongue) -> Result<String, EngineError> {
        /// A part of a word: known already, or the place of it among those
        /// that are looked up together.
        enum Part {
            Known(String),
            Asked(usize),
        }
        let text = prepared(text, tongue);
        let chunks: Vec<Chunk<'_>> = text.split_whitespace().map(|raw| self.chunk(raw)).collect();
        let mut asked = Vec::new();
        let mut plan = Vec::new();
        for (place, chunk) in chunks.iter().enumerate() {
            let (before, after) = around(&chunks, place);
            let pieces = pieces(chunk.core);
            let (first, last) = (pieces.first().copied(), pieces.last().copied());
            let mut parts = Vec::new();
            for piece in pieces {
                let before = if Some(piece) == first { before } else { PAUSE };
                let after = if Some(piece) == last { after } else { PAUSE };
                if piece.starts_with(|sign: char| sign.is_ascii_digit()) {
                    parts.push(Part::Known(self.number(piece, tongue, before)?));
                } else {
                    parts.push(Part::Asked(asked.len()));
                    asked.push(Word {
                        text: piece,
                        before,
                        after,
                    });
                }
            }
            plan.push((chunk, parts));
        }
        let found = self.words(tongue, &asked)?;
        let said = plan.into_iter().map(|(chunk, parts)| {
            let parts = parts.into_iter().map(|part| match part {
                Part::Known(sounds) => sounds,
                Part::Asked(place) => found.get(place).cloned().unwrap_or_default(),
            });
            let parts = parts.collect::<Vec<_>>().join(" ");
            format!("{}{parts}{}", chunk.lead, chunk.trail)
        });
        Ok(said.collect::<Vec<_>>().join(" ").replace('-', ""))
    }

    /// The sounds of an English word that no dictionary has, with the marks
    /// around it kept. `digits` reads the digits in it.
    pub(super) fn english(
        &self,
        text: &str,
        tongue: Tongue,
        digits: impl Fn(&str) -> String,
    ) -> Result<String, EngineError> {
        let mut out = Vec::new();
        for raw in text.split_whitespace() {
            let chunk = self.chunk(raw);
            if chunk.core.is_empty() {
                continue;
            }
            let mut said = Vec::new();
            for piece in pieces(chunk.core) {
                let piece = piece.trim_matches('\'');
                if piece.starts_with(|sign: char| sign.is_ascii_digit()) {
                    said.push(digits(piece));
                } else if piece.contains(char::is_alphanumeric) {
                    let word = Word {
                        text: piece,
                        before: PAUSE,
                        after: PAUSE,
                    };
                    said.append(&mut self.words(tongue, &[word])?);
                }
            }
            out.push(format!("{}{}{}", chunk.lead, said.join(" "), chunk.trail));
        }
        Ok(out.join(" "))
    }

    /// `raw` without the marks at its ends, and those.
    fn chunk<'a>(&self, raw: &'a str) -> Chunk<'a> {
        let mark = |sign: char| {
            NO_WIDTH.contains(&sign) || self.mark.is_match(sign.encode_utf8(&mut [0; 4]))
        };
        let begun = raw.trim_start_matches(mark);
        let core = begun.trim_end_matches(mark);
        if !core.contains(char::is_alphanumeric) {
            return Chunk {
                lead: raw,
                core: "",
                trail: "",
            };
        }
        Chunk {
            lead: &raw[..raw.len() - begun.len()],
            core,
            trail: &begun[core.len()..],
        }
    }

    /// The sounds of a row of digits.
    fn number(&self, digits: &str, tongue: Tongue, before: char) -> Result<String, EngineError> {
        let read = |digits: &str, before| {
            let pieces = self.numbers.get(tongue.code())?;
            said(digits.parse().ok()?, tongue.counting()?, pieces, before)
        };
        let found = if digits.len() <= LONGEST_NUMBER {
            read(digits, before)
        } else {
            let each = (0..digits.len()).map(|at| read(&digits[at..=at], PAUSE));
            each.collect::<Option<Vec<_>>>().map(|each| each.join(" "))
        };
        found.ok_or(EngineError::NoResult)
    }

    /// The sounds of each word: from the lists where they have it, or from the
    /// model.
    fn words(&self, tongue: Tongue, words: &[Word<'_>]) -> Result<Vec<String>, EngineError> {
        let listed = self.lexicon.get(tongue.code());
        let mut found: Vec<Option<String>> = words
            .iter()
            .map(|word| {
                let listed = listed?;
                let between = format!("{}\t{}\t{}", word.text, word.before, word.after);
                let sounds = listed.between.get(&between);
                sounds.or_else(|| listed.plain.get(word.text)).cloned()
            })
            .collect();
        let missing: Vec<&Word<'_>> = words
            .iter()
            .zip(&found)
            .filter_map(|(word, found)| found.is_none().then_some(word))
            .collect();
        let mut guessed = self.guessed(tongue, &missing)?.into_iter();
        for empty in found.iter_mut().filter(|found| found.is_none()) {
            *empty = guessed.next();
        }
        Ok(found.into_iter().map(Option::unwrap_or_default).collect())
    }

    /// The sounds the model gives for each word.
    fn guessed(&self, tongue: Tongue, words: &[&Word<'_>]) -> Result<Vec<String>, EngineError> {
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let letter = |letter: &str| self.letters.get(letter).copied().unwrap_or(self.unknown);
        let sign = |sign: char| letter(sign.encode_utf8(&mut [0; 4]));
        let rows: Vec<Vec<i64>> = words
            .iter()
            .map(|word| {
                let start = [
                    letter(&format!("<{}>", tongue.code())),
                    sign(word.before),
                    letter("<s1>"),
                ];
                let text = word.text.to_lowercase();
                let text = text.chars().take(LONGEST_WORD).map(sign);
                let end = [letter("<s2>"), sign(word.after)];
                start.into_iter().chain(text).chain(end).collect()
            })
            .collect();
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut chars = Vec::with_capacity(rows.len() * width);
        let mut empty = Vec::with_capacity(rows.len() * width);
        for row in &rows {
            chars.extend_from_slice(row);
            chars.resize(chars.len() + width - row.len(), 0);
            empty.extend((0..width).map(|at| at >= row.len()));
        }
        let shape = [rows.len(), width];
        let best: Vec<i64> = self.graph.run(
            move || {
                Ok(ort::inputs![
                    "chars" => tensor(shape, chars)?,
                    "pad" => tensor(shape, empty)?,
                ]
                .into())
            },
            "best",
        )?;
        let steps = best.chunks(width * STEPS);
        Ok(rows
            .iter()
            .zip(steps)
            .map(|(row, steps)| self.read_out(&steps[..steps.len().min(row.len() * STEPS)]))
            .collect())
    }

    /// The signs of what the model wrote: one that follows itself counts once,
    /// and 0 is none.
    fn read_out(&self, steps: &[i64]) -> String {
        let mut before = 0;
        let mut out = String::new();
        for &step in steps {
            if step != before && step != 0 {
                let sign = usize::try_from(step).ok();
                out.push_str(sign.and_then(|at| self.written.get(at)).map_or("", |s| s));
            }
            before = step;
        }
        out
    }
}

/// `text` with what the words lists do not know put right: the digits of
/// Hindi, the quotes of French, and a space after a danda.
fn prepared(text: &str, tongue: Tongue) -> String {
    let signs: Vec<char> = text
        .chars()
        .filter(|sign| !NO_WIDTH.contains(sign))
        .map(|sign| match sign {
            '«' => '“',
            '»' => '”',
            '०'..='९' => char::from_digit(u32::from(sign) - u32::from('०'), 10).unwrap_or(sign),
            _ => sign,
        })
        .collect();
    let digit = |at: Option<usize>| {
        at.and_then(|at| signs.get(at))
            .is_some_and(char::is_ascii_digit)
    };
    // The space in "12 000", which is one number in French.
    let groups = |at: usize| {
        let ends = |sign: &char| !sign.is_alphanumeric() && *sign != '_';
        tongue == Tongue::French
            && matches!(signs[at], ' ' | '\u{a0}' | '\u{202f}')
            && digit(at.checked_sub(1))
            && (1..=3).all(|on| digit(Some(at + on)))
            && signs.get(at + 4).is_none_or(ends)
    };
    let mut out = String::with_capacity(text.len());
    for (at, &sign) in signs.iter().enumerate() {
        let next = signs.get(at + 1);
        match sign {
            _ if groups(at) => {}
            '%' if out.trim_end().ends_with(|sign: char| sign.is_ascii_digit()) => {
                out.truncate(out.trim_end().len());
                out.push(' ');
                out.push_str(tongue.percent());
            }
            '।' | '॥' => {
                out.push(sign);
                if next.is_some_and(|next| !next.is_whitespace()) {
                    out.push(' ');
                }
            }
            _ => out.push(sign),
        }
    }
    out
}

/// The numbers and the words in `core`, such as `22` and `h` in `22h`.
fn pieces(core: &str) -> Vec<&str> {
    let digit = |sign: char| sign.is_ascii_digit();
    let mut found = Vec::new();
    let mut rest = core;
    while let Some(first) = rest.chars().next() {
        let end = if digit(first) {
            rest.find(|sign| !digit(sign))
        } else {
            rest.find(digit)
        };
        let (piece, after) = rest.split_at(end.unwrap_or(rest.len()));
        rest = after;
        let piece = piece.trim_matches(['-', '.', ',', '/', ':']);
        if piece.contains(char::is_alphanumeric) {
            found.push(piece);
        }
    }
    found
}

/// The last letter before the word at `place` and the first one after it, in
/// small letters.
fn around(chunks: &[Chunk<'_>], place: usize) -> (char, char) {
    let small = |letter: Option<char>| {
        let mut small = letter?.to_lowercase();
        small.next()
    };
    let here = &chunks[place];
    let before = place
        .checked_sub(1)
        .and_then(|before| chunks.get(before))
        .filter(|before| here.lead.is_empty() && before.trail.is_empty())
        .and_then(|before| small(before.core.chars().last()));
    let after = chunks
        .get(place + 1)
        .filter(|after| here.trail.is_empty() && after.lead.is_empty())
        .and_then(|after| small(after.core.chars().next()));
    (before.unwrap_or(PAUSE), after.unwrap_or(PAUSE))
}

#[cfg(test)]
mod tests {
    use super::{Tongue, pieces, prepared};

    #[test]
    fn a_text_is_made_ready_for_its_language() {
        let french = |text| prepared(text, Tongue::French);

        assert_eq!(
            french("«\u{a0}12 000 euros\u{a0}»"),
            "“\u{a0}12000 euros\u{a0}”"
        );
        assert_eq!(french("12 0000 et 1 234 567"), "12 0000 et 1234567");
        assert_eq!(french("50 % ou 5%"), "50 pour cent ou 5 pour cent");
        assert_eq!(prepared("१२३।हाँ॥ ५%", Tongue::Hindi), "123। हाँ॥ 5 प्रतिशत");
        assert_eq!(prepared("12 000", Tongue::Spanish), "12 000");
        assert_eq!(prepared("%", Tongue::Hindi), "%");
    }

    #[test]
    fn a_word_is_parted_from_the_numbers_in_it() {
        assert_eq!(pieces("22h30"), ["22", "h", "30"]);
        assert_eq!(pieces("3.14"), ["3", "14"]);
        assert_eq!(pieces("COVID-19"), ["COVID", "19"]);
        assert_eq!(pieces("l'ami"), ["l'ami"]);
        assert!(pieces("--").is_empty());
    }
}
