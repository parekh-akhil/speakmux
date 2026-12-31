//! What was said so far, by the person and by the agent: what the language
//! model is given to answer.

use speakmux_providers::chat::{Message, Role};

/// The most characters of the conversation the language model is given. What
/// was said before is left out.
const MOST: usize = 48_000;

/// What the language model is always told, before what the owner tells it.
const SPOKEN: &str = "You are speaking with a person by voice. What you write is read aloud to \
                      them. Answer in one to three short sentences unless they ask for more. \
                      Write plain spoken words only: no lists, headings, emoji, links or other \
                      markup, and write out numbers and symbols the way they are said. Their \
                      words come from speech recognition and may hold small mistakes.";

/// What the person and the agent said, in order.
#[derive(Default)]
pub(super) struct Conversation(Vec<Item>);

struct Item {
    id: String,
    role: Role,
    text: String,
    /// The pieces of an answer that was spoken: where each ends in `text`,
    /// and when it ends in the audio, in milliseconds.
    pieces: Vec<(usize, u64)>,
}

impl Conversation {
    /// Whether there is an item `id`.
    pub(super) fn has(&self, id: &str) -> bool {
        self.0.iter().any(|item| item.id == id)
    }

    /// Adds the item `id`, in which `role` says `text`. An answer that is
    /// still to be spoken says nothing yet.
    pub(super) fn add(&mut self, id: &str, role: Role, text: &str) {
        self.0.push(Item {
            id: id.to_owned(),
            role,
            text: text.trim().to_owned(),
            pieces: Vec::new(),
        });
    }

    fn item(&mut self, id: &str) -> Option<&mut Item> {
        self.0.iter_mut().rev().find(|item| item.id == id)
    }

    /// The agent begins to say `piece` in the answer `id`. Gives the text
    /// that was added.
    pub(super) fn say(&mut self, id: &str, piece: &str) -> String {
        let Some(item) = self.item(id) else {
            return String::new();
        };
        let space = if item.text.is_empty() { "" } else { " " };
        let added = format!("{space}{piece}");
        item.text.push_str(&added);
        let until = item.pieces.last().map_or(0, |(_, ms)| *ms);
        item.pieces.push((item.text.len(), until));
        added
    }

    /// The audio of the answer `id` is now `ms` long.
    pub(super) fn sounded(&mut self, id: &str, ms: u64) {
        if let Some(last) = self.item(id).and_then(|item| item.pieces.last_mut()) {
            last.1 = ms;
        }
    }

    /// What the answer `id` says so far.
    pub(super) fn text(&self, id: &str) -> &str {
        let item = self.0.iter().rev().find(|item| item.id == id);
        item.map_or("", |item| item.text.as_str())
    }

    /// The person heard only the first `ms` milliseconds of the answer `id`:
    /// it ends there. Of a piece that was cut, as many of its words are kept
    /// as fit the time. `false` when there is no such answer.
    pub(super) fn truncate(&mut self, id: &str, ms: u64) -> bool {
        let Some(item) = self.item(id).filter(|item| item.role == Role::Assistant) else {
            return false;
        };
        let (mut start, mut from) = (0, 0);
        for (place, &(end, until)) in item.pieces.iter().enumerate() {
            if until > ms {
                let piece = &item.text[start..end];
                let heard = ms.saturating_sub(from);
                let words = piece.split_whitespace().count() as u64 * heard / (until - from);
                let kept = usize::try_from(words).unwrap_or(usize::MAX);
                let kept: Vec<&str> = piece.split_whitespace().take(kept).collect();
                let kept = format!("{} {}", &item.text[..start], kept.join(" "));
                kept.trim().clone_into(&mut item.text);
                item.pieces.truncate(place);
                if item.text.len() > start {
                    item.pieces.push((item.text.len(), ms));
                }
                break;
            }
            (start, from) = (end, until);
        }
        true
    }

    /// What the language model is asked with: how to speak, then what the
    /// owner or the app tells it as `instructions`, and `language`, when it
    /// is fixed; then the conversation. An answer of which nothing was
    /// spoken is left out, and what one side said in a row is one message.
    pub(super) fn messages(
        &self,
        instructions: Option<&str>,
        language: Option<&str>,
    ) -> Vec<Message> {
        let mut told = SPOKEN.to_owned();
        if let Some(language) = language {
            told.push_str(" The conversation is in the language with the code ");
            told.push_str(language);
            told.push('.');
        }
        if let Some(instructions) = instructions {
            told.push_str("\n\n");
            told.push_str(instructions);
        }
        let mut left = MOST;
        let mut first = self.0.len();
        for (place, item) in self.0.iter().enumerate().rev() {
            let length = item.text.chars().count();
            // The newest is always given.
            if length > left && place + 1 < self.0.len() {
                break;
            }
            left = left.saturating_sub(length);
            first = place;
        }
        let mut messages = vec![Message::new(Role::System, told)];
        for item in self.0[first..].iter().filter(|item| !item.text.is_empty()) {
            match messages.last_mut() {
                Some(last) if last.role == item.role => {
                    last.text.push(' ');
                    last.text.push_str(&item.text);
                }
                _ => messages.push(Message::new(item.role, item.text.as_str())),
            }
        }
        messages
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn said(conversation: &Conversation) -> Vec<(Role, String)> {
        let messages = conversation.messages(None, None);
        messages
            .into_iter()
            .skip(1)
            .map(|message| (message.role, message.text))
            .collect()
    }

    /// One question and an answer of two pieces, a second each.
    fn answered() -> Conversation {
        let mut talk = Conversation::default();
        talk.add("q", Role::User, " How far is it? ");
        talk.add("a", Role::Assistant, "");
        assert_eq!(talk.say("a", "It is four miles."), "It is four miles.");
        talk.sounded("a", 1_000);
        assert_eq!(talk.say("a", "You can walk there."), " You can walk there.");
        talk.sounded("a", 2_000);
        talk
    }

    #[test]
    fn the_owner_and_the_language_are_in_the_first_message() {
        let messages = Conversation::default().messages(Some("Sell shoes."), Some("hi"));
        assert_eq!(messages.len(), 1);
        assert!(messages[0].text.starts_with(SPOKEN));
        assert!(messages[0].text.ends_with("code hi.\n\nSell shoes."));
    }

    #[test]
    fn an_answer_ends_where_the_person_stopped_it() {
        for (ms, text) in [
            (0, None),
            (500, Some("It is")),
            (1_000, Some("It is four miles.")),
            (1_500, Some("It is four miles. You can")),
            (9_000, Some("It is four miles. You can walk there.")),
        ] {
            let mut talk = answered();
            assert!(talk.truncate("a", ms));
            let answer = said(&talk).get(1).map(|(_, text)| text.clone());
            assert_eq!(answer.as_deref(), text, "{ms}");
        }
        assert!(!answered().truncate("q", 0), "the person's own words");
        assert!(!answered().truncate("zq", 0));
    }

    #[test]
    fn an_answer_can_be_cut_twice() {
        let mut talk = answered();
        talk.truncate("a", 1_500);
        talk.truncate("a", 500);
        assert_eq!(talk.text("a"), "It is");
    }

    #[test]
    fn what_one_side_says_in_a_row_is_one_message() {
        let mut talk = Conversation::default();
        talk.add("1", Role::User, "I want");
        talk.add("2", Role::Assistant, "");
        talk.add("3", Role::User, "two shoes");
        assert_eq!(said(&talk), [(Role::User, "I want two shoes".to_owned())]);
    }

    #[test]
    fn a_long_conversation_loses_its_start() {
        let mut talk = Conversation::default();
        talk.add("1", Role::User, "first");
        talk.add("2", Role::Assistant, &"x".repeat(MOST));
        talk.add("3", Role::User, "last");
        assert_eq!(said(&talk), [(Role::User, "last".to_owned())]);

        talk.add("4", Role::User, &"y".repeat(MOST + 1));
        assert_eq!(said(&talk).len(), 1, "the newest is always there");
    }
}
