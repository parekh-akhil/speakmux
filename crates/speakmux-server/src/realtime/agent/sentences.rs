//! Cuts the answer of a language model into sentences while it is written,
//! so that the first one is spoken before the last one is known.

/// The fewest characters of a piece that ends at the end of a sentence. A
/// shorter one, such as `Dr.` or `1.`, waits for more.
const FEWEST: usize = 12;

/// The most characters of a piece: a longer sentence is cut between words.
const MOST: usize = 300;

/// What ends a sentence when a space follows it.
const ENDS: [char; 3] = ['.', '!', '?'];

/// What ends a sentence whatever follows it.
const FULL_ENDS: [char; 7] = ['।', '॥', '。', '！', '？', '؟', '\n'];

/// What may come between the end of a sentence and the space.
const CLOSERS: [char; 6] = ['"', '\'', ')', ']', '”', '’'];

/// Marks of formatting, which are not read aloud.
const MARKS: [char; 3] = ['*', '`', '#'];

/// The text of an answer that no piece was made of yet.
#[derive(Default)]
pub(super) struct Sentences {
    held: String,
}

impl Sentences {
    /// The pieces that `text`, the next of the answer, completes.
    pub(super) fn push(&mut self, text: &str) -> Vec<String> {
        self.held
            .extend(text.chars().filter(|c| !MARKS.contains(c)));
        let mut pieces = Vec::new();
        while let Some(end) = self.end_of_piece() {
            let rest = self.held.split_off(end);
            let piece = std::mem::replace(&mut self.held, rest);
            pieces.extend(spoken(&piece));
        }
        pieces
    }

    /// The last piece, when the answer is over.
    pub(super) fn end(&mut self) -> Option<String> {
        spoken(&std::mem::take(&mut self.held))
    }

    /// Where the first piece ends, in bytes.
    fn end_of_piece(&self) -> Option<usize> {
        let mut characters = self.held.char_indices().enumerate().peekable();
        let mut ended = false;
        let mut space = None;
        while let Some((count, (at, character))) = characters.next() {
            let after = at + character.len_utf8();
            if character.is_whitespace() {
                space = Some(after);
            }
            ended = ENDS.contains(&character) || (ended && CLOSERS.contains(&character));
            let full = FULL_ENDS.contains(&character);
            let before_space = characters
                .peek()
                .is_some_and(|(_, (_, next))| next.is_whitespace());
            if count + 1 >= FEWEST && (full || (ended && before_space)) {
                return Some(after);
            }
            if count + 1 >= MOST {
                return Some(space.unwrap_or(after));
            }
        }
        None
    }
}

/// `piece` without the space around it, when it has something to say.
fn spoken(piece: &str) -> Option<String> {
    let piece = piece.trim();
    piece
        .chars()
        .any(char::is_alphanumeric)
        .then(|| piece.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pieces of `text` when it comes in parts of `size` characters.
    fn cut(text: &str, size: usize) -> Vec<String> {
        let mut sentences = Sentences::default();
        let characters: Vec<char> = text.chars().collect();
        let mut pieces: Vec<String> = characters
            .chunks(size)
            .flat_map(|part| sentences.push(&part.iter().collect::<String>()))
            .collect();
        pieces.extend(sentences.end());
        pieces
    }

    #[test]
    fn an_answer_is_cut_at_the_ends_of_its_sentences() {
        for size in [1, 3, 500] {
            assert_eq!(
                cut(
                    "Good morning! It costs 3.50 dollars. \"Is that fine?\" she asked.",
                    size
                ),
                [
                    "Good morning!",
                    "It costs 3.50 dollars.",
                    "\"Is that fine?\"",
                    "she asked."
                ]
            );
            assert_eq!(
                cut("नमस्ते, आप कैसे हैं।मैं ठीक हूँ, धन्यवाद।", size),
                ["नमस्ते, आप कैसे हैं।", "मैं ठीक हूँ, धन्यवाद।"]
            );
        }
    }

    #[test]
    fn a_short_start_waits_for_more() {
        assert_eq!(cut("Dr. Rao is in. Yes.", 1), ["Dr. Rao is in.", "Yes."]);
        assert_eq!(cut("Yes.", 1), ["Yes."]);
    }

    #[test]
    fn what_cannot_be_spoken_is_left_out() {
        assert_eq!(cut("**Bold** and `code` here.", 2), ["Bold and code here."]);
        assert_eq!(cut("... \n---\n 🙂", 1), Vec::<String>::new());
    }

    #[test]
    fn a_sentence_without_an_end_is_cut_between_words() {
        let pieces = cut(&"word ".repeat(200), 7);
        assert!(pieces.len() > 3, "{}", pieces.len());
        assert!(pieces.iter().all(|piece| piece.ends_with("word")));
    }
}
