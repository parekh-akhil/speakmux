//! Speech made faster without a higher pitch.
//!
//! The model can speak faster itself, but then leaves out words, most of all
//! at the end of a short sentence. So it speaks at its usual speed, and the
//! sound is made shorter here: overlapping windows of it are put closer
//! together, each moved a little to where it fits best on the one before
//! (waveform similarity overlap-add).

/// How many windows make a second, each half over the next: one is 30
/// thousandths of a second, longer than a period of the lowest voice.
const WINDOWS: u32 = 66;

/// How far a window is moved to fit, as a share of its length.
const REACH: usize = 3;

/// Every how many samples are compared, and how many places a window is moved
/// by at first. The best place is then looked for around it.
const COARSE: usize = 4;

/// `samples`, `rate` to a second, `speed` times as fast. A speed that is not
/// over 1 changes nothing.
#[must_use]
// The lengths are of a few minutes of sound, which convert exactly.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub(crate) fn faster(samples: &[f32], rate: u32, speed: f32) -> Vec<f32> {
    let half = (rate / WINDOWS) as usize;
    let window = 2 * half;
    // A comparison that is false for no number.
    let faster = speed > 1.0;
    if !faster || half == 0 || samples.len() <= window {
        return samples.to_vec();
    }
    let speed = f64::from(speed);
    let length = (samples.len() as f64 / speed).round() as usize;
    let reach = window / REACH;
    // Silence after the end, so that every window is whole.
    let mut from = samples.to_vec();
    from.resize(samples.len() + 2 * (window + reach), 0.0);

    let fade: Vec<f32> = (0..half)
        .map(|at| {
            let turn = std::f32::consts::PI * (at as f32 + 0.5) / half as f32;
            0.5 - 0.5 * turn.cos()
        })
        .collect();
    let mut made = from[..window].to_vec();
    let mut before = 0;
    while made.len() < length + half {
        let at = made.len() - half;
        let ideal = ((at as f64 * speed) as usize).min(samples.len());
        // What would follow in the sound as it was.
        let follows = before + half;
        let place = best(&from, follows, ideal, reach, window);
        for (step, up) in fade.iter().enumerate() {
            made[at + step] = made[at + step] * (1.0 - up) + from[place + step] * up;
        }
        made.extend_from_slice(&from[place + half..place + window]);
        before = place;
    }
    made.truncate(length);
    made
}

/// The place within `reach` of `ideal` whose window is most like the one at
/// `follows`.
fn best(from: &[f32], follows: usize, ideal: usize, reach: usize, window: usize) -> usize {
    let wanted = &from[follows..(follows + window).min(from.len())];
    let likeness = |place: usize| {
        let (mut both, mut own) = (0.0_f32, 1e-6_f32);
        let found = from[place..].iter().step_by(COARSE);
        for (a, b) in wanted.iter().step_by(COARSE).zip(found) {
            both += a * b;
            own += b * b;
        }
        both / own.sqrt()
    };
    let most = |places: &mut dyn Iterator<Item = usize>| {
        places
            .map(|place| (likeness(place), place))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(ideal, |(_, place)| place)
    };
    let last = from.len() - window;
    let first = ideal.saturating_sub(reach);
    let near = most(&mut (first..=(ideal + reach).min(last)).step_by(COARSE));
    most(&mut (near.saturating_sub(COARSE)..=(near + COARSE).min(last)))
}

#[cfg(test)]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
mod tests {
    use super::faster;

    const RATE: u32 = 44_100;

    fn tone(pitch: f32, seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize)
            .map(|at| (at as f32 * pitch * std::f32::consts::TAU / RATE as f32).sin() * 0.5)
            .collect()
    }

    /// How often `samples` rise through zero in a second.
    fn pitch(samples: &[f32]) -> f32 {
        let rises = samples
            .windows(2)
            .filter(|two| two[0] < 0.0 && two[1] >= 0.0);
        rises.count() as f32 * RATE as f32 / samples.len() as f32
    }

    #[test]
    fn faster_speech_is_shorter_and_keeps_its_pitch_and_loudness() {
        for voice in [85.0, 200.0, 440.0] {
            for speed in [1.05, 1.25, 1.5, 2.0] {
                let made = faster(&tone(voice, 2.0), RATE, speed);
                let expected = 2.0 * RATE as f32 / speed;
                assert!((made.len() as f32 - expected).abs() <= 1.0);
                let heard = pitch(&made);
                assert!(
                    (heard - voice).abs() < voice * 0.03,
                    "{voice} {speed}: {heard}"
                );
                let middle = &made[2_000..made.len() - 4_000];
                let loud = middle.iter().map(|x| x * x).sum::<f32>() / middle.len() as f32;
                assert!(
                    (loud.sqrt() - 0.5 / 2_f32.sqrt()).abs() < 0.02,
                    "{voice} {speed}"
                );
            }
        }
    }

    #[test]
    fn every_part_of_the_sound_stays() {
        // Six tones of different pitch, one after the other.
        let pitches = [100.0, 150.0, 220.0, 330.0, 480.0, 700.0];
        let sound: Vec<f32> = pitches.iter().flat_map(|&at| tone(at, 0.4)).collect();
        let made = faster(&sound, RATE, 2.0);
        for (part, wanted) in made.chunks(made.len() / 6).zip(pitches) {
            let heard = pitch(&part[2_000..part.len() - 2_000]);
            assert!((heard - wanted).abs() < wanted * 0.15, "{wanted}: {heard}");
        }
    }

    #[test]
    fn a_usual_speed_or_a_moment_of_sound_is_left_as_it_is() {
        let sound = tone(200.0, 0.5);
        for speed in [0.7, 1.0, f32::NAN] {
            assert_eq!(faster(&sound, RATE, speed), sound);
        }
        assert_eq!(faster(&sound[..100], RATE, 2.0), sound[..100]);
        assert!(faster(&[], RATE, 2.0).is_empty());
    }
}
