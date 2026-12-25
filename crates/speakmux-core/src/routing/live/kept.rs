//! The audio of a live session that is not settled yet: what a session with
//! another provider, or the next one with the same, is sent again.

use std::collections::VecDeque;
use std::time::Duration;

use bytes::Bytes;

use crate::routing::loudness::has_speech;

/// The most of a phrase that is kept, in seconds.
const MOST: u64 = 30;

/// The bytes of one sample.
const SAMPLE: u64 = 2;

/// What the client asks of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step {
    /// More audio, at the client's rate.
    Audio(Bytes),
    /// The phrase ends here.
    Commit,
    /// Nothing for now, and the session is to stay open.
    KeepOpen,
    /// No more audio comes.
    Finish,
}

/// The steps since the last phrase whose words are complete. Places in the
/// audio are counted in bytes of the client's audio.
#[derive(Debug)]
pub(super) struct Kept {
    rate: u32,
    /// Audio and ends of phrases, in order.
    steps: VecDeque<Step>,
    /// Where the first audio here is.
    start: u64,
    /// Where the next audio will be.
    end: u64,
    finished: bool,
}

impl Kept {
    /// Nothing yet, of audio at `rate` Hz.
    pub(super) fn at(rate: u32) -> Self {
        Self {
            rate: rate.max(1),
            steps: VecDeque::new(),
            start: 0,
            end: 0,
            finished: false,
        }
    }

    pub(super) fn push(&mut self, step: &Step) {
        match step {
            Step::Audio(audio) => {
                self.end += length(audio);
                self.steps.push_back(step.clone());
            }
            Step::Commit => self.steps.push_back(Step::Commit),
            Step::KeepOpen => {}
            Step::Finish => self.finished = true,
        }
    }

    /// Lets go of the start of a phrase that is longer than is kept.
    pub(super) fn trim(&mut self) {
        let most = self.bytes(Duration::from_secs(MOST));
        self.cut(self.end.saturating_sub(most), true);
    }

    /// The words of the first phrase the client ended are complete.
    pub(super) fn answered(&mut self) {
        while let Some(step) = self.steps.pop_front() {
            match step {
                Step::Audio(audio) => self.start += length(&audio),
                _ => return,
            }
        }
    }

    /// The words of a phrase that ended at `place` are complete.
    pub(super) fn ended(&mut self, place: u64) {
        self.cut(place, false);
    }

    /// Lets go of silence but for its last second, for a session that is
    /// opened while nobody speaks.
    pub(super) fn only_the_end(&mut self) {
        let second = self.bytes(Duration::from_secs(1));
        self.cut(self.end.saturating_sub(second), false);
    }

    /// Lets go of the audio before `place`. The ends of phrases on the way
    /// stay, each still to be answered, when it goes `past_ends`; otherwise
    /// the first of them stops it.
    fn cut(&mut self, place: u64, past_ends: bool) {
        // Whole samples only.
        let place = place - place % SAMPLE;
        let mut ends = 0;
        while self.start < place {
            match self.steps.pop_front() {
                Some(Step::Audio(mut audio)) => {
                    let over = place - self.start;
                    if length(&audio) > over {
                        let _ = audio.split_to(usize::try_from(over).unwrap_or(audio.len()));
                        self.start = place;
                        self.steps.push_front(Step::Audio(audio));
                    } else {
                        self.start += length(&audio);
                    }
                }
                Some(step) if past_ends => {
                    debug_assert_eq!(step, Step::Commit);
                    ends += 1;
                }
                Some(step) => {
                    self.steps.push_front(step);
                    return;
                }
                None => break,
            }
        }
        for _ in 0..ends {
            self.steps.push_front(Step::Commit);
        }
    }

    /// Whether nothing here waits for words: no phrase the client ended, and
    /// no audio as loud as speech.
    pub(super) fn is_quiet(&self) -> bool {
        self.steps.iter().all(|step| match step {
            Step::Audio(audio) => !has_speech(audio, self.rate),
            _ => false,
        })
    }

    /// All of it, to be sent again.
    pub(super) fn steps(&self) -> Vec<Step> {
        self.steps.iter().cloned().collect()
    }

    pub(super) fn is_finished(&self) -> bool {
        self.finished
    }

    /// Where the first audio here is.
    pub(super) fn start(&self) -> u64 {
        self.start
    }

    /// How many bytes of audio are here.
    pub(super) fn held(&self) -> u64 {
        self.end - self.start
    }

    /// The bytes of the audio that plays for `time`.
    pub(super) fn bytes(&self, time: Duration) -> u64 {
        let samples = time.as_millis() * u128::from(self.rate) / 1_000;
        u64::try_from(samples).unwrap_or(u64::MAX / SAMPLE) * SAMPLE
    }

    /// How long audio of `bytes` plays, in seconds.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn seconds(&self, bytes: u64) -> f64 {
        // Exact for any session: 2^53 bytes are thousands of years.
        (bytes / SAMPLE) as f64 / f64::from(self.rate)
    }

    /// The place `seconds` into the audio.
    pub(super) fn place(&self, seconds: f64) -> u64 {
        let time = Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or_default();
        self.bytes(time)
    }
}

fn length(audio: &Bytes) -> u64 {
    u64::try_from(audio.len()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of audio at 1 kHz, so that a byte is half a millisecond.
    fn kept(steps: &[Step]) -> Kept {
        let mut kept = Kept::at(1_000);
        for step in steps {
            kept.push(step);
        }
        kept
    }

    fn audio(bytes: &'static [u8]) -> Step {
        Step::Audio(Bytes::from_static(bytes))
    }

    #[test]
    fn a_phrase_that_is_answered_is_let_go_with_its_end() {
        let mut kept = kept(&[
            audio(b"aabb"),
            Step::KeepOpen,
            Step::Commit,
            audio(b"cc"),
            Step::Commit,
            audio(b"dd"),
        ]);

        kept.ended(6);
        assert_eq!(kept.steps()[0], Step::Commit, "a pause ends no commit");
        kept.answered();
        assert_eq!(kept.steps(), [audio(b"cc"), Step::Commit, audio(b"dd")]);
        assert_eq!(kept.start(), 4);
        kept.answered();
        assert_eq!((kept.steps(), kept.start()), (vec![audio(b"dd")], 6));
        assert!(!kept.is_finished());
    }

    #[test]
    fn a_pause_cuts_whole_samples_where_the_phrase_ended() {
        let mut kept = kept(&[audio(b"aabb"), audio(b"ccddee")]);

        kept.ended(7);

        assert_eq!(kept.steps(), [audio(b"ddee")]);
        assert_eq!((kept.start(), kept.held()), (6, 4));
        assert!((kept.seconds(kept.start()) - 0.003).abs() < 1e-9);
        assert_eq!(kept.place(0.003), 6);
    }

    #[test]
    fn thirty_seconds_are_kept_and_every_end_of_a_phrase() {
        let mut kept = Kept::at(1_000);
        kept.push(&Step::Audio(Bytes::from(vec![0; 10_000])));
        kept.push(&Step::Commit);
        kept.push(&Step::Audio(Bytes::from(vec![0; 62_000])));

        kept.trim();

        assert_eq!((kept.start(), kept.held()), (12_000, 60_000));
        assert_eq!(kept.steps()[0], Step::Commit);
        assert_eq!(kept.steps().len(), 2);
    }

    #[test]
    fn only_silence_without_an_open_end_is_quiet() {
        let loud = Step::Audio(Bytes::from(3_000_i16.to_le_bytes().repeat(40)));
        let silence = Step::Audio(Bytes::from(vec![0; 6_000]));
        assert!(kept(&[]).is_quiet());
        assert!(!kept(&[silence.clone(), loud]).is_quiet());
        assert!(!kept(&[silence.clone(), Step::Commit]).is_quiet());

        let mut kept = kept(&[silence]);
        assert!(kept.is_quiet());
        kept.only_the_end();
        assert_eq!((kept.start(), kept.held()), (4_000, 2_000));
    }
}
