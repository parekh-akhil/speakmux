//! Reading recordings in the formats the models take, and cutting long ones.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;

use speakmux_local::clip::{
    ClipError, SAMPLE_RATE, pcm, pieces, read as read_up_to, without_silent_ends,
};

const RATE: usize = SAMPLE_RATE as usize;

fn read(file: Vec<u8>) -> Result<Vec<f32>, ClipError> {
    read_up_to(file, 60)
}

fn testdata(name: &str) -> Vec<u8> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/audio");
    fs::read(folder.join(name)).unwrap()
}

/// A WAV file of 16-bit samples, `channels` of them in each frame.
fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let bytes = u32::try_from(samples.len() * 2).unwrap();
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(channels.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * u32::from(channels) * 2).to_le_bytes());
    wav.extend((channels * 2).to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    wav
}

/// `seconds` of a tone of 440 Hz at half of full loudness.
fn tone(rate: u32, seconds: f32) -> Vec<i16> {
    let count = (rate as f32 * seconds) as usize;
    let turn = std::f32::consts::TAU * 440.0 / rate as f32;
    (0..count)
        .map(|at| ((at as f32 * turn).sin() * 16_384.0) as i16)
        .collect()
}

/// The loudness of `samples`, as the root of the mean square.
fn loudness(samples: &[f32]) -> f32 {
    let sum: f32 = samples.iter().map(|sample| sample * sample).sum();
    (sum / samples.len() as f32).sqrt()
}

#[test]
fn a_recording_at_any_rate_becomes_one_channel_at_the_rate_of_the_models() {
    for rate in [8_000, 11_025, 16_000, 22_050, 44_100, 48_000] {
        let samples = read(wav(rate, 1, &tone(rate, 2.0))).unwrap();
        assert!(
            samples.len().abs_diff(2 * RATE) <= 2,
            "{rate}: {}",
            samples.len()
        );
        let middle = loudness(&samples[RATE / 2..RATE]);
        assert!(
            (middle - 0.5 / 2_f32.sqrt()).abs() < 0.01,
            "{rate}: {middle}"
        );
    }
}

#[test]
fn channels_are_mixed_into_one() {
    let left = tone(16_000, 1.0);
    // The right channel is silent, so the mix is half as loud.
    let both: Vec<i16> = left.iter().flat_map(|&sample| [sample, 0]).collect();
    let samples = read(wav(16_000, 2, &both)).unwrap();
    assert_eq!(samples.len(), RATE);
    let mixed = loudness(&samples);
    assert!((mixed - 0.25 / 2_f32.sqrt()).abs() < 0.01, "{mixed}");
}

#[test]
fn the_recordings_of_the_tests_are_read_whole() {
    let samples = read(testdata("hi-weather.wav")).unwrap();
    let seconds = speakmux_core::speech::wav_duration(&testdata("hi-weather.wav")).unwrap();
    let read = samples.len() as f64 / RATE as f64;
    assert!((read - seconds.as_secs_f64()).abs() < 0.01, "{read}");
}

#[test]
fn what_is_no_recording_or_one_of_another_format_is_told_apart() {
    assert_eq!(read(Vec::new()).unwrap_err(), ClipError::Format);
    assert_eq!(
        read(b"hello, this is text".repeat(100)).unwrap_err(),
        ClipError::Format
    );
    // An Ogg page that begins Opus.
    let mut opus = b"OggS\0\x02".to_vec();
    opus.extend([0; 20]);
    opus.extend([1, 19]);
    opus.extend(b"OpusHead\x01\x01\0\0\x80\xbb\0\0\0\0\0");
    assert_eq!(read(opus).unwrap_err(), ClipError::Format);
    // A WAV file without a sample.
    assert_eq!(read(wav(16_000, 1, &[])).unwrap_err(), ClipError::Damaged);
}

#[test]
fn a_recording_that_ends_too_soon_counts_as_far_as_it_goes() {
    let mut cut = testdata("en-weather.wav");
    let whole = read(cut.clone()).unwrap().len();
    cut.truncate(cut.len() / 2);
    let half = read(cut).unwrap().len();
    assert!(half.abs_diff(whole / 2) < RATE / 10, "{half} of {whole}");
}

#[test]
fn a_recording_that_is_too_long_is_refused() {
    let samples = tone(8_000, 3.0);
    assert!(read_up_to(wav(8_000, 1, &samples), 3).is_ok());
    assert_eq!(
        read_up_to(wav(8_000, 1, &samples), 2).unwrap_err(),
        ClipError::TooLong
    );
}

/// Speech with a pause of half a second in it, at each of `pauses` in seconds.
fn speech(seconds: usize, pauses: &[f32]) -> Vec<f32> {
    let mut samples: Vec<f32> = (0..seconds * RATE)
        .map(|at| if at % 40 < 20 { 0.3 } else { -0.3 })
        .collect();
    for pause in pauses {
        let start = (pause * RATE as f32) as usize;
        samples[start..start + RATE / 2].fill(0.0);
    }
    samples
}

#[test]
fn a_long_recording_is_cut_in_its_pauses() {
    let samples = speech(70, &[5.0, 22.0, 47.0]);
    let found = pieces(&samples, 30 * RATE);
    assert_eq!(found.len(), 3, "{found:?}");
    assert_eq!((found[0].start, found[2].end), (0, samples.len()));
    for (cut, pause) in [(found[0].end, 22.0), (found[1].end, 47.0)] {
        let at = cut as f32 / RATE as f32;
        assert!((pause..pause + 0.5).contains(&at), "{at}");
    }
    assert_eq!(found[0].end, found[1].start);
    assert_eq!(found[1].end, found[2].start);
}

#[test]
fn a_short_recording_stays_whole_and_no_piece_is_too_long() {
    let whole = pieces(&speech(30, &[10.0]), 30 * RATE);
    assert_eq!((whole.len(), whole[0].clone()), (1, 0..30 * RATE));
    let endless = speech(100, &[]);
    let found = pieces(&endless, 30 * RATE);
    assert!(found.iter().all(|piece| piece.len() <= 30 * RATE));
    assert_eq!(
        found.iter().map(ExactSizeIterator::len).sum::<usize>(),
        endless.len()
    );
}

#[test]
fn silence_is_left_out() {
    assert!(pieces(&vec![0.0; 10 * RATE], 30 * RATE).is_empty());
    assert!(pieces(&[], 30 * RATE).is_empty());
    let mut samples = speech(20, &[]);
    samples.extend(vec![0.0002; 60 * RATE]);
    let found = pieces(&samples, 30 * RATE);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn speech_loses_its_silent_ends_but_for_a_pause() {
    const SPOKEN: usize = 44_100;
    let quiet = |seconds: f32| vec![0.0005_f32; (seconds * 44_100.0) as usize];
    let tone: Vec<f32> = tone(44_100, 1.0)
        .iter()
        .map(|&sample| f32::from(sample) / 32_768.0)
        .collect();
    // The pause in the middle stays.
    let speech = [quiet(0.5), tone.clone(), quiet(0.4), tone, quiet(0.9)].concat();
    let cut = without_silent_ends(&speech, 44_100);
    let expected = 2 * SPOKEN + SPOKEN * 8 / 10;
    assert!(cut.len().abs_diff(expected) <= 900, "{}", cut.len());
    assert!(loudness(&cut[..4_000]) < 0.001);

    // A short end stays as it is, and so does silence alone.
    let whole = [0.5_f32; 100];
    assert_eq!(without_silent_ends(&whole, 44_100), whole);
    assert_eq!(without_silent_ends(&quiet(1.0), 44_100).len(), SPOKEN);
    assert!(without_silent_ends(&[], 44_100).is_empty());
}

#[test]
fn samples_become_whole_numbers_that_do_not_run_over() {
    assert_eq!(pcm(&[0.0, 0.5, -1.0, 1.5]), [0, 0, 0, 64, 0, 128, 255, 127]);
}
