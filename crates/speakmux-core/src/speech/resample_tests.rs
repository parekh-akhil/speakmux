#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use super::*;

/// A second of a tone of `pitch` Hz at `rate` Hz.
fn tone(pitch: f64, rate: u32) -> Vec<i16> {
    (0..rate)
        .map(|at| {
            let turn = std::f64::consts::TAU * pitch * f64::from(at) / f64::from(rate);
            (turn.sin() * 10_000.0).round() as i16
        })
        .collect()
}

fn bytes(samples: &[i16]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

fn samples(audio: &[u8]) -> Vec<i16> {
    let pairs = audio.as_chunks::<2>().0.iter();
    pairs.map(|&pair| i16::from_le_bytes(pair)).collect()
}

fn whole(from: u32, to: u32, audio: &[i16]) -> Vec<i16> {
    let mut resampler = Resampler::new(from, to).unwrap();
    let mut out = resampler.push(&bytes(audio)).to_vec();
    out.extend_from_slice(&resampler.end());
    samples(&out)
}

/// The strongest sample away from the ends, where the filter meets silence.
fn loudest(samples: &[i16]) -> u16 {
    let inner = &samples[400..samples.len() - 400];
    inner.iter().map(|s| s.unsigned_abs()).max().unwrap()
}

const PAIRS: [(u32, u32); 6] = [
    (24_000, 16_000),
    (24_000, 8_000),
    (48_000, 16_000),
    (8_000, 24_000),
    (16_000, 24_000),
    (48_000, 24_000),
];

#[test]
fn a_tone_keeps_its_length_its_pitch_and_its_place() {
    for (from, to) in PAIRS {
        let out = whole(from, to, &tone(440.0, from));

        let expected = tone(440.0, to);
        assert_eq!(out.len(), expected.len(), "{from} to {to}");
        let off = out
            .iter()
            .zip(&expected)
            .skip(400)
            .take(expected.len() - 800);
        let worst = off.map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst < 60, "{from} to {to}: off by {worst}");
    }
}

#[test]
fn what_the_lower_rate_cannot_hold_does_not_fold_back() {
    let out = whole(24_000, 8_000, &tone(5_500.0, 24_000));

    assert!(loudest(&out) < 60, "{}", loudest(&out));
}

#[test]
fn the_pieces_do_not_change_the_audio() {
    let audio = tone(300.0, 24_000);
    let expected = whole(24_000, 16_000, &audio);
    let mut resampler = Resampler::new(24_000, 16_000).unwrap();
    let mut out = Vec::new();

    for piece in audio.chunks(7) {
        out.extend_from_slice(&resampler.push(&bytes(piece)));
        assert!(resampler.held.len() < 100, "only what is needed is held");
    }
    out.extend_from_slice(&resampler.end());

    assert_eq!(samples(&out), expected);
}

#[test]
fn the_loudest_sample_is_not_turned_around() {
    let out = whole(8_000, 24_000, &vec![i16::MAX; 2_000]);

    assert!(out[600..5_000].iter().all(|&s| s > 32_000));
}

#[test]
fn equal_rates_need_nothing() {
    assert!(Resampler::new(16_000, 16_000).is_none());
    assert!(Resampler::new(0, 16_000).is_none());
    assert!(Resampler::new(16_000, 0).is_none());
}
