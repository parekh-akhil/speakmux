//! The items of a session: in OpenAI's format each phrase is an item with an
//! id, which the events about its words carry.

use std::collections::VecDeque;

/// The ids of the phrases of a session.
#[derive(Debug)]
pub(super) struct Items {
    /// The part of the ids that is this session's.
    session: String,
    made: u64,
    /// The phrase that is being said, once something was said of it.
    current: Option<String>,
    /// The phrases the client ended whose words are still to come.
    committed: VecDeque<String>,
    /// The last phrase that was ended.
    last: Option<String>,
}

/// A phrase that was ended just now.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Ended {
    pub(super) id: String,
    /// The phrase before it.
    pub(super) previous: Option<String>,
}

impl Items {
    pub(super) fn of(session: &str) -> Self {
        Self {
            session: session.to_owned(),
            made: 0,
            current: None,
            committed: VecDeque::new(),
            last: None,
        }
    }

    fn new_id(&mut self) -> String {
        self.made += 1;
        format!("item_{}_{}", self.session, self.made)
    }

    /// The phrase that words belong to when they come now: the first whose
    /// words are still to come, or the one that is being said.
    pub(super) fn heard(&mut self) -> String {
        if let Some(id) = self.committed.front() {
            return id.clone();
        }
        self.begun()
    }

    /// The phrase that is being said, even while the words of an earlier one
    /// are still to come.
    pub(super) fn begun(&mut self) -> String {
        if let Some(id) = &self.current {
            return id.clone();
        }
        let id = self.new_id();
        self.current = Some(id.clone());
        id
    }

    /// Whether words of a phrase that was ended are still to come.
    pub(super) fn waits(&self) -> bool {
        !self.committed.is_empty()
    }

    /// An id for an item that is no phrase, which follows the last one:
    /// `previous` of what is given. One the client `chose` is taken as it is.
    pub(super) fn other(&mut self, chose: Option<String>) -> Ended {
        let id = chose.unwrap_or_else(|| self.new_id());
        Ended {
            previous: self.last.replace(id.clone()),
            id,
        }
    }

    fn end(&mut self) -> Ended {
        let id = match self.current.take() {
            Some(id) => id,
            None => self.new_id(),
        };
        Ended {
            previous: self.last.replace(id.clone()),
            id,
        }
    }

    /// The client ends the phrase that is being said.
    pub(super) fn commit(&mut self) -> Ended {
        let ended = self.end();
        self.committed.push_back(ended.id.clone());
        ended
    }

    /// The words of a phrase the client ended are complete: its id. `None`
    /// when there is no such phrase.
    pub(super) fn answered(&mut self) -> Option<String> {
        self.committed.pop_front()
    }

    /// The provider ends the phrase that is being said.
    pub(super) fn paused(&mut self) -> Ended {
        self.end()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_phrase_keeps_its_id_from_its_first_words_to_its_last() {
        let mut items = Items::of("s");

        let first = items.heard();
        assert_eq!(items.heard(), first);
        let ended = items.commit();
        assert_eq!(
            (ended.id.as_str(), &ended.previous),
            (first.as_str(), &None)
        );
        assert_eq!(items.heard(), first, "its last words are still to come");
        assert_eq!(items.answered().unwrap(), first);

        let second = items.heard();
        assert_ne!(second, first);
        let ended = items.paused();
        assert_eq!(ended.id, second);
        assert_eq!(ended.previous, Some(first));
        assert_eq!(items.answered(), None);
    }

    #[test]
    fn phrases_that_are_ended_at_once_are_answered_in_order() {
        let mut items = Items::of("s");
        let first = items.commit().id;
        let second = items.commit().id;
        assert_ne!(first, second);

        assert_eq!(items.heard(), first);
        assert_eq!(items.answered().unwrap(), first);
        assert_eq!(items.heard(), second);
        assert_eq!(items.answered().unwrap(), second);
    }
}
