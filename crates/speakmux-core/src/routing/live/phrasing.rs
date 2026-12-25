//! What the client was told of the phrase that is being said, so that a
//! phrase which goes on in another session is still told as one.

use crate::speech::{LiveEvent, Phrase};

/// The phrase that is being said.
#[derive(Default)]
pub(super) struct Phrasing {
    /// When the session's first audio was said, in seconds after the
    /// client's first.
    began: f64,
    started: bool,
    /// Whether words came of it that may still change.
    partial: bool,
    /// The settled words the client was told. They cannot be taken back.
    told: String,
    /// Whether another session told them.
    carried: bool,
    /// The settled words of this session, each with the place in the audio
    /// it had been sent by then.
    settled: Vec<(String, u64)>,
    /// Settled words whose audio is let go, so that no session says them
    /// again.
    before: String,
}

impl Phrasing {
    /// Another session goes on with the audio from `place`, `began` seconds
    /// after the client's first.
    pub(super) fn carry(&mut self, place: u64, began: f64) {
        self.began = began;
        for (text, sent) in self.settled.drain(..) {
            if place > 0 && sent <= place {
                self.before.push_str(&text);
            }
        }
        self.carried = !self.told.is_empty();
    }

    /// Whether something was said of a phrase that is not over.
    pub(super) fn is_under_way(&self) -> bool {
        self.started || self.partial || !self.told.is_empty()
    }

    /// What the client is told of `event`, which came once the audio up to
    /// `sent` was sent. Words that another session settled before come as
    /// ones that may change, until the phrase is over.
    pub(super) fn heard(&mut self, event: LiveEvent, sent: u64) -> Option<LiveEvent> {
        match event {
            LiveEvent::SpeechStarted { at } => {
                let known = std::mem::replace(&mut self.started, true);
                (!known).then_some(LiveEvent::SpeechStarted {
                    at: at + self.began,
                })
            }
            LiveEvent::Partial { text } => {
                self.partial |= !text.is_empty();
                Some(LiveEvent::Partial {
                    text: joined(&self.before, text),
                })
            }
            LiveEvent::Settled { text } => {
                self.settled.push((text.clone(), sent));
                if !self.carried {
                    self.told.push_str(&text);
                    return Some(LiveEvent::Settled { text });
                }
                let so_far = self.settled.iter().map(|(text, _)| text.as_str());
                Some(LiveEvent::Partial {
                    text: joined(&self.before, so_far.collect()),
                })
            }
            LiveEvent::Phrase(phrase) => Some(LiveEvent::Phrase(self.over(phrase))),
        }
    }

    fn over(&mut self, mut phrase: Phrase) -> Phrase {
        let said = std::mem::take(self);
        self.began = said.began;
        for word in &mut phrase.words {
            word.start += said.began;
            word.end += said.began;
        }
        phrase.text = if said.carried && phrase.text.is_empty() {
            said.told.trim().to_owned()
        } else {
            joined(&said.before, phrase.text)
        };
        phrase
    }
}

/// `text` after `before`, parted by a space.
fn joined(before: &str, text: String) -> String {
    let before = before.trim();
    if before.is_empty() {
        return text;
    }
    let text = text.trim_start();
    if text.is_empty() {
        return before.to_owned();
    }
    format!("{before} {text}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::Word;

    fn settled(text: &str) -> LiveEvent {
        LiveEvent::Settled {
            text: text.to_owned(),
        }
    }

    fn partial(text: &str) -> LiveEvent {
        LiveEvent::Partial {
            text: text.to_owned(),
        }
    }

    fn phrase(text: &str, at: f64) -> LiveEvent {
        LiveEvent::Phrase(Phrase {
            text: text.to_owned(),
            words: vec![Word {
                word: text.to_owned(),
                start: at,
                end: at + 1.0,
            }],
            ..Phrase::default()
        })
    }

    #[test]
    fn one_session_is_passed_on_as_it_is() {
        let mut phrasing = Phrasing::default();
        let events = [
            LiveEvent::SpeechStarted { at: 0.5 },
            partial("he"),
            settled("hello"),
            settled(" you"),
            phrase("hello you", 0.5),
        ];
        for event in events {
            assert_eq!(phrasing.heard(event.clone(), 10), Some(event));
        }
        assert!(!phrasing.is_under_way());
    }

    /// The words the client has cannot be taken back, so those of the next
    /// session do not follow them: they come as ones that may change, and
    /// all together at the end.
    #[test]
    fn a_phrase_that_goes_on_elsewhere_is_told_once() {
        let mut phrasing = Phrasing::default();
        phrasing.heard(LiveEvent::SpeechStarted { at: 1.0 }, 10);
        phrasing.heard(settled("hello"), 10);

        phrasing.carry(4, 2.0);

        let again = LiveEvent::SpeechStarted { at: 0.0 };
        assert_eq!(phrasing.heard(again, 10), None);
        assert_eq!(phrasing.heard(settled("hallo"), 12), Some(partial("hallo")));
        assert_eq!(
            phrasing.heard(settled(" you"), 14),
            Some(partial("hallo you"))
        );
        let over = phrasing.heard(phrase("hallo you", 0.5), 16);
        assert_eq!(over, Some(phrase("hallo you", 2.5)));
        assert_eq!(phrasing.heard(settled("bye"), 18), Some(settled("bye")));
    }

    #[test]
    fn words_whose_audio_is_gone_stay_in_front() {
        let mut phrasing = Phrasing::default();
        phrasing.heard(settled("one"), 10);
        phrasing.heard(settled(" two"), 20);

        phrasing.carry(10, 0.0);

        assert_eq!(phrasing.heard(partial("two"), 30), Some(partial("one two")));
        let over = phrasing.heard(phrase("two three", 0.0), 40).map(text);
        assert_eq!(over.as_deref(), Some("one two three"));
    }

    #[test]
    fn a_session_that_hears_nothing_again_takes_no_words_away() {
        let mut phrasing = Phrasing::default();
        phrasing.heard(settled("hello"), 10);
        phrasing.carry(0, 0.0);

        let over = phrasing.heard(LiveEvent::Phrase(Phrase::default()), 20);

        assert_eq!(over.map(text).as_deref(), Some("hello"));
    }

    fn text(event: LiveEvent) -> String {
        match event {
            LiveEvent::Phrase(phrase) => phrase.text,
            _ => String::new(),
        }
    }
}
