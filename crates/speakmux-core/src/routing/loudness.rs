//! Whether audio is likely to hold speech, by how loud it is: enough to tell
//! a provider that stopped answering from one with nothing to answer.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

/// How loud speech is at the least: the mean square of its samples, that of
/// a level of 2% of the loudest (-34 dB). The noise of a quiet room is well
/// below it. Speech from far away can be too, and is then not counted.
const LOUD: f64 = 655.0 * 655.0;

/// How much of it there must be. A cough or a door is no speech.
const ENOUGH: Duration = Duration::from_secs(3);

/// The speech a provider was sent since it last said anything.
#[derive(Debug)]
pub(super) struct Loudness {
    /// The samples of one stretch, which is loud or not: 20 milliseconds.
    stretch: usize,
    unanswered: Mutex<Unanswered>,
}

#[derive(Debug, Default)]
struct Unanswered {
    /// When its first loud stretch was sent.
    since: Option<Instant>,
    /// How much of it was loud.
    loud: Duration,
}

impl Loudness {
    /// For audio at `rate` Hz.
    pub(super) fn at(rate: u32) -> Self {
        Self {
            stretch: stretch(rate),
            unanswered: Mutex::default(),
        }
    }

    /// `audio`, mono PCM of signed 16-bit little-endian samples, was sent.
    pub(super) fn sent(&self, audio: &[u8]) {
        let loud = audio
            .chunks(self.stretch * 2)
            .filter(|chunk| is_loud(chunk));
        let samples: usize = loud.map(|chunk| chunk.len() / 2).sum();
        if samples == 0 {
            return;
        }
        let stretches = u32::try_from(samples / self.stretch).unwrap_or(u32::MAX);
        let mut unanswered = self.locked();
        unanswered.since.get_or_insert_with(Instant::now);
        unanswered.loud += Duration::from_millis(20) * stretches;
    }

    /// How long the provider, `heard_from` last then, has left speech
    /// unanswered.
    pub(super) fn unanswered_for(&self, heard_from: Instant) -> Duration {
        let mut unanswered = self.locked();
        match unanswered.since {
            Some(since) if since > heard_from => {
                if unanswered.loud < ENOUGH {
                    Duration::ZERO
                } else {
                    since.elapsed()
                }
            }
            _ => {
                *unanswered = Unanswered::default();
                Duration::ZERO
            }
        }
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, Unanswered> {
        self.unanswered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether some of `audio`, mono PCM at `rate` Hz, is as loud as speech.
pub(super) fn has_speech(audio: &[u8], rate: u32) -> bool {
    audio.chunks(stretch(rate) * 2).any(is_loud)
}

/// The samples of one stretch at `rate` Hz.
fn stretch(rate: u32) -> usize {
    usize::try_from(rate / 50).unwrap_or(1).max(1)
}

/// Whether the samples of `chunk` are as loud as speech.
#[allow(clippy::cast_precision_loss)]
fn is_loud(chunk: &[u8]) -> bool {
    // Exact: the sum of a stretch is far below 2^53.
    let (samples, _) = chunk.as_chunks::<2>();
    let square = |sample: &[u8; 2]| f64::from(i16::from_le_bytes(*sample)).powi(2);
    !samples.is_empty() && samples.iter().map(square).sum::<f64>() / samples.len() as f64 >= LOUD
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audio at 16 kHz of samples that change between `level` and its
    /// opposite.
    fn audio(level: i16, millis: usize) -> Vec<u8> {
        let one = [level.to_le_bytes(), (-level).to_le_bytes()].concat();
        one.repeat(millis * 8)
    }

    #[tokio::test(start_paused = true)]
    async fn only_speech_that_was_not_answered_counts() {
        let loudness = Loudness::at(16_000);
        let start = Instant::now();
        tokio::time::advance(Duration::from_secs(1)).await;

        loudness.sent(&audio(100, 60_000));
        tokio::time::advance(Duration::from_secs(60)).await;
        assert_eq!(
            loudness.unanswered_for(start),
            Duration::ZERO,
            "a quiet room"
        );

        loudness.sent(&audio(3_000, 1_000));
        tokio::time::advance(Duration::from_secs(20)).await;
        assert_eq!(loudness.unanswered_for(start), Duration::ZERO, "a cough");

        loudness.sent(&audio(3_000, 2_000));
        assert_eq!(loudness.unanswered_for(start), Duration::from_secs(20));

        let answered = Instant::now();
        assert_eq!(loudness.unanswered_for(answered), Duration::ZERO);
        tokio::time::advance(Duration::from_secs(30)).await;
        assert_eq!(
            loudness.unanswered_for(answered),
            Duration::ZERO,
            "all is answered"
        );
    }
}
