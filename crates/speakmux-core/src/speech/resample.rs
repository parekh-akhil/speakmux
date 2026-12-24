//! Changing the rate of audio while it arrives, for a provider that takes
//! another rate than the client has.
//!
//! Each new sample is a weighted sum of the samples around its place: a sinc
//! under a Hann window, cut off below half of the lower of the two rates, so
//! that nothing above it folds back into the speech. The weights depend only
//! on where the new sample falls between two old ones, and there are few such
//! places, so they are worked out once.

use bytes::Bytes;

/// The zero crossings of the sinc on each side: enough for speech.
const CROSSINGS: f64 = 16.0;

/// How much of the lower band is kept: the rest is the slope of the filter.
const KEPT: f64 = 0.92;

/// Changes mono PCM, signed 16-bit little-endian, from one rate to another,
/// piece by piece.
pub(crate) struct Resampler {
    /// The rates, divided by what they share.
    from: usize,
    to: usize,
    /// The weights of each place between two old samples.
    weights: Vec<Vec<f64>>,
    /// The old samples that new ones still need; before the first ones,
    /// silence.
    held: Vec<f64>,
    /// The next new sample is this many `to`ths of an old sample after the
    /// first that `held` holds and its weights reach.
    place: usize,
}

impl Resampler {
    /// One from `from` Hz to `to` Hz; `None` when they are the same, or one
    /// is 0.
    pub(crate) fn new(from: u32, to: u32) -> Option<Self> {
        if from == to || from == 0 || to == 0 {
            return None;
        }
        let shared = gcd(from, to);
        let cutoff = KEPT * (f64::from(to) / f64::from(from)).min(1.0);
        let reach = CROSSINGS / cutoff;
        let from = usize::try_from(from / shared).ok()?;
        let to = usize::try_from(to / shared).ok()?;
        // The weights reach `half` samples to each side of a place.
        let half = count(reach.ceil());
        let weights = (0..to)
            .map(|place| weights(ratio(place, to), half, cutoff, reach))
            .collect();
        Some(Self {
            from,
            to,
            weights,
            held: vec![0.0; half - 1],
            place: 0,
        })
    }

    /// What `audio`, whole samples, completes.
    pub(crate) fn push(&mut self, audio: &[u8]) -> Bytes {
        let samples = audio.as_chunks::<2>().0.iter();
        self.held
            .extend(samples.map(|&sample| f64::from(i16::from_le_bytes(sample))));
        let mut out = Vec::new();
        loop {
            let first = self.place / self.to;
            let Some(weights) = self.weights.get(self.place % self.to) else {
                break;
            };
            let Some(around) = self.held.get(first..first + weights.len()) else {
                break;
            };
            let sum: f64 = around.iter().zip(weights).map(|(a, b)| a * b).sum();
            out.extend_from_slice(&sample(sum).to_le_bytes());
            self.place += self.from;
        }
        let done = (self.place / self.to).min(self.held.len());
        self.held.drain(..done);
        self.place -= done * self.to;
        out.into()
    }

    /// The end of the audio: what still needed samples that will not come.
    pub(crate) fn end(&mut self) -> Bytes {
        let half = self.weights.first().map_or(0, Vec::len) / 2;
        self.push(&vec![0; half * 2])
    }
}

/// The weights of the samples around a place `after` a sample, between 0
/// and 1, `half` of them on each side.
fn weights(after: f64, half: usize, cutoff: f64, reach: f64) -> Vec<f64> {
    let mut weights: Vec<f64> = (0..2 * half)
        .map(|at| {
            let away = ratio(at, 1) - ratio(half - 1, 1) - after;
            if away.abs() >= reach {
                return 0.0;
            }
            let window = 0.5 + 0.5 * (std::f64::consts::PI * away / reach).cos();
            window * sinc(away * cutoff)
        })
        .collect();
    // Silence stays silent and a constant stays what it is, at every place.
    let sum: f64 = weights.iter().sum();
    for weight in &mut weights {
        *weight /= sum;
    }
    weights
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    let turned = std::f64::consts::PI * x;
    turned.sin() / turned
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

// Both are far below 2^52, so they convert exactly.
#[allow(clippy::cast_precision_loss)]
fn ratio(a: usize, b: usize) -> f64 {
    a as f64 / b as f64
}

// A small whole number above 0.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn count(value: f64) -> usize {
    value as usize
}

// `as` holds a value outside the range to its ends.
#[allow(clippy::cast_possible_truncation)]
fn sample(value: f64) -> i16 {
    value.round() as i16
}

#[cfg(test)]
#[path = "resample_tests.rs"]
mod tests;
