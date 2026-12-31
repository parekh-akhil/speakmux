//! Finds where a person starts and stops speaking, for a model that
//! transcribes finished clips and has no live transcription.
//!
//! The audio is measured in stretches of 20 ms, and one is loud from
//! [`LOUD`] on. Someone speaks once most of the last stretches were loud, and
//! stops after a silence. This tells speech from silence, not from other
//! sounds: a loud noise is a phrase without words.

use std::collections::VecDeque;

use bytes::Bytes;

/// The stretches of one second.
const STRETCHES: usize = 50;

/// The bytes of one sample.
const SAMPLE: usize = 2;

/// The mean square of a loud stretch: about -38 decibels of the loudest
/// sound there is.
const LOUD: f64 = 400.0 * 400.0;

/// How many more loud stretches than quiet ones begin a phrase: 160 ms.
const BEGINS: u32 = 8;

/// The stretches kept of what was heard before a phrase began, so that its
/// first sound is not lost: 400 ms, of which the last began it.
const KEPT: usize = 20;

/// The longest phrase, in seconds. A longer one goes on as another.
const LONGEST: usize = 30;

/// The longest phrase whose end the client says, in seconds.
pub(super) const LONGEST_COMMITTED: usize = 120;

/// What was found in the audio.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Found {
    /// Someone began to speak, this many milliseconds after the first audio.
    Began(u64),
    /// Someone stopped, or spoke for [`LONGEST`]: what was said, and when it
    /// ended.
    Ended(Bytes, u64),
    /// More was said than [`LONGEST_COMMITTED`] holds. Said once for a phrase.
    Full,
}

/// Takes the audio of a session, mono PCM of 16 bits.
pub(super) struct Pauses {
    /// The bytes of a stretch.
    stretch: usize,
    /// How many quiet stretches end a phrase; `None` leaves that to the
    /// client.
    silence: Option<usize>,
    /// The start of the next stretch.
    cut: Vec<u8>,
    /// How many stretches there were.
    heard: u64,
    /// What was heard last, while nobody speaks.
    before: VecDeque<Vec<u8>>,
    /// How sure it is that someone speaks.
    loud: u32,
    /// The phrase, while someone speaks.
    phrase: Option<Vec<u8>>,
    /// The quiet stretches at its end.
    quiet: usize,
    full: bool,
}

impl Pauses {
    /// For audio at `rate` Hz, where a silence of `silence_ms` ends a phrase
    /// or, with `None`, only [`commit`](Self::commit) does.
    pub(super) fn new(rate: u32, silence_ms: Option<u32>) -> Self {
        let rate = usize::try_from(rate).unwrap_or(usize::MAX / SAMPLE);
        let stretches = |ms: u32| usize::try_from(ms.div_ceil(20)).unwrap_or(usize::MAX);
        Self {
            stretch: (rate / STRETCHES).max(1) * SAMPLE,
            silence: silence_ms.map(|ms| stretches(ms).max(1)),
            cut: Vec::new(),
            heard: 0,
            before: VecDeque::new(),
            loud: 0,
            phrase: None,
            quiet: 0,
            full: false,
        }
    }

    /// What `audio`, whole samples, makes known.
    pub(super) fn push(&mut self, audio: &[u8]) -> Vec<Found> {
        self.cut.extend_from_slice(audio);
        let whole = self.cut.len() - self.cut.len() % self.stretch;
        let rest = self.cut.split_off(whole);
        let heard = std::mem::replace(&mut self.cut, rest);
        heard
            .chunks_exact(self.stretch)
            .filter_map(|stretch| self.take(stretch))
            .collect()
    }

    /// The client ends the phrase: all that was heard of it, which is empty
    /// when nobody spoke.
    pub(super) fn commit(&mut self) -> Bytes {
        let mut said = self.phrase.take().unwrap_or_default();
        if !said.is_empty() || self.silence.is_none() {
            said.append(&mut self.cut);
        }
        self.start_over();
        said.into()
    }

    fn start_over(&mut self) {
        self.before.clear();
        self.loud = 0;
        self.quiet = 0;
        self.full = false;
    }

    fn millis(&self) -> u64 {
        self.heard * 20
    }

    fn take(&mut self, stretch: &[u8]) -> Option<Found> {
        self.heard += 1;
        let Some(silence) = self.silence else {
            return self.keep(stretch);
        };
        let loud = is_loud(stretch);
        let Some(phrase) = &mut self.phrase else {
            return self.wait(stretch, loud);
        };
        phrase.extend_from_slice(stretch);
        self.quiet = if loud { 0 } else { self.quiet + 1 };
        let over = self.quiet >= silence || phrase.len() >= LONGEST * STRETCHES * self.stretch;
        if !over {
            return None;
        }
        let said = self.phrase.take().unwrap_or_default();
        self.start_over();
        Some(Found::Ended(said.into(), self.millis()))
    }

    /// Nobody spoke before `stretch`.
    fn wait(&mut self, stretch: &[u8], loud: bool) -> Option<Found> {
        self.before.push_back(stretch.to_vec());
        if self.before.len() > KEPT {
            self.before.pop_front();
        }
        self.loud = if loud {
            self.loud + 1
        } else {
            self.loud.saturating_sub(1)
        };
        if self.loud < BEGINS {
            return None;
        }
        self.phrase = Some(self.before.drain(..).flatten().collect());
        let began = self.millis().saturating_sub(u64::from(BEGINS) * 20);
        self.loud = 0;
        Some(Found::Began(began))
    }

    /// Everything is of the phrase, up to the most it may have.
    fn keep(&mut self, stretch: &[u8]) -> Option<Found> {
        let phrase = self.phrase.get_or_insert_default();
        if phrase.len() < LONGEST_COMMITTED * STRETCHES * self.stretch {
            phrase.extend_from_slice(stretch);
            return None;
        }
        (!std::mem::replace(&mut self.full, true)).then_some(Found::Full)
    }
}

fn is_loud(stretch: &[u8]) -> bool {
    let squares = stretch.as_chunks::<SAMPLE>().0.iter().map(|sample| {
        let sample = f64::from(i16::from_le_bytes(*sample));
        sample * sample
    });
    // A stretch has far fewer samples than an `f64` counts.
    squares.sum::<f64>() / (stretch.len() / SAMPLE) as f64 >= LOUD
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    const RATE: u32 = 16_000;

    /// `ms` of a tone as loud as `level`, or of silence at 0.
    fn sound(ms: usize, level: i16) -> Vec<u8> {
        (0..ms * 16)
            .flat_map(|at| (if at / 20 % 2 == 0 { level } else { -level }).to_le_bytes())
            .collect()
    }

    /// Pushes `audio` in pieces that fit no stretch.
    fn push(pauses: &mut Pauses, audio: &[u8]) -> Vec<Found> {
        audio
            .chunks(1_234)
            .flat_map(|piece| pauses.push(piece))
            .collect()
    }

    #[test]
    fn a_phrase_begins_with_its_sound_and_ends_after_a_silence() {
        let mut pauses = Pauses::new(RATE, Some(500));
        assert_eq!(push(&mut pauses, &sound(1_000, 100)), []);

        let mut found = push(&mut pauses, &sound(600, 3_000));
        found.extend(push(&mut pauses, &sound(480, 0)));
        assert_eq!(found, [Found::Began(1_000)]);

        let ended = push(&mut pauses, &sound(60, 0));
        let [Found::Ended(said, 2_100)] = ended.as_slice() else {
            panic!("{ended:?}");
        };
        // 240 ms from before it began, its 600 ms and the 500 ms of silence.
        assert_eq!(said.len(), 1_340 * 32);
        assert_eq!(push(&mut pauses, &sound(1_000, 0)), []);
    }

    #[test]
    fn a_click_is_not_speech() {
        let mut pauses = Pauses::new(RATE, Some(500));
        for _ in 0..20 {
            assert_eq!(push(&mut pauses, &sound(60, 9_000)), []);
            assert_eq!(push(&mut pauses, &sound(200, 0)), []);
        }
    }

    #[test]
    fn a_short_silence_does_not_end_a_phrase() {
        let mut pauses = Pauses::new(RATE, Some(500));
        for _ in 0..5 {
            push(&mut pauses, &sound(300, 3_000));
            let found = push(&mut pauses, &sound(400, 0));
            assert!(!found.iter().any(|found| matches!(found, Found::Ended(..))));
        }
        assert!(!pauses.commit().is_empty(), "the client may end it");
        assert!(pauses.commit().is_empty(), "nothing was said since");
    }

    #[test]
    fn speech_without_an_end_is_cut() {
        let mut pauses = Pauses::new(RATE, Some(500));
        let found = push(&mut pauses, &sound(31_000, 3_000));
        assert!(matches!(found[1], Found::Ended(..)), "{}", found.len());
        assert!(matches!(found[2], Found::Began(_)), "{}", found.len());
    }

    #[test]
    fn without_a_silence_only_the_client_ends_a_phrase() {
        let mut pauses = Pauses::new(RATE, None);
        let audio = sound(1_005, 0);
        assert_eq!(push(&mut pauses, &audio), []);
        assert_eq!(pauses.commit(), audio);

        let found = push(&mut pauses, &sound(121_000, 0));
        assert_eq!(found, [Found::Full]);
    }
}
