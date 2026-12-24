//! The audio of one or more answers, cut in every place it may arrive cut.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bytes::Bytes;

use super::super::Speech;
use super::*;
use crate::speech::join;

const PCM16: AudioFormat = AudioFormat::Pcm16 {
    sample_rate: 24_000,
};

/// A WAV file at `rate` with `samples` after a `data` length of `length`,
/// then `after`.
fn wav(rate: u32, samples: &[u8], length: u32, after: &[u8]) -> Vec<u8> {
    let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&(rate * 2).to_le_bytes());
    file.extend_from_slice(b"\x02\0\x10\0data");
    file.extend_from_slice(&length.to_le_bytes());
    file.extend_from_slice(samples);
    file.extend_from_slice(after);
    file
}

fn plain(samples: &[u8]) -> Vec<u8> {
    wav(8_000, samples, u32::try_from(samples.len()).unwrap(), b"")
}

/// What a stream of `answers` gives when each arrives in pieces of `size`.
fn stitched(
    format: AudioFormat,
    answers: &[Vec<u8>],
    size: usize,
) -> Result<Vec<u8>, ProviderError> {
    let mut stitch = Stitch::new(format);
    let mut out = Vec::new();
    let mut keep = |given: Option<Bytes>| {
        if let Some(given) = given {
            assert!(!given.is_empty());
            out.extend_from_slice(&given);
        }
    };
    for answer in answers {
        stitch.begin(format)?;
        for piece in answer.chunks(size) {
            keep(stitch.push(Bytes::copy_from_slice(piece))?);
        }
        keep(stitch.end()?);
    }
    Ok(out)
}

/// The samples of a stitched WAV stream, whose header is checked.
fn samples(stream: &[u8]) -> &[u8] {
    let (header, samples) = stream.split_at(WAV_HEADER);
    assert_eq!(&header[..4], b"RIFF");
    assert_eq!(header[4..8], [0xFF; 4]);
    assert_eq!(header[40..44], [0xFF; 4]);
    samples
}

#[test]
fn wav_answers_become_one_stream_however_they_are_cut() {
    let answers = [
        plain(b"aabbcc"),
        wav(8_000, b"ddee", u32::MAX, b""),
        wav(8_000, b"ff", 0, b""),
        wav(8_000, b"gghh", 4, b"LIST\x02\0\0\0hi"),
    ];
    for size in 1..80 {
        let stream = stitched(AudioFormat::Wav, &answers, size).unwrap();
        assert_eq!(samples(&stream), b"aabbccddeeffgghh", "pieces of {size}");
    }
}

#[test]
fn a_stream_holds_the_samples_the_joined_answers_hold() {
    let cases = [
        plain(b"aabbc"),
        wav(8_000, b"aabb", 4, b"not chunks at all"),
        wav(8_000, b"aab", 3, b"\0LIST\x02\0\0\0hi"),
        wav(8_000, b"aabb", 4, b"data\x04\0\0\0ccdd"),
        wav(8_000, b"aabb", 400, b""),
        wav(8_000, b"aabb", 4, b"LIST\x02\0"),
    ];
    for case in cases {
        let answers = vec![case, plain(b"zz")];
        let speeches: Vec<Speech> = answers
            .iter()
            .map(|audio| Speech {
                audio: Bytes::from(audio.clone()),
                format: AudioFormat::Wav,
                ignored: Vec::new(),
                tokens: None,
                provider_requests: Vec::new(),
            })
            .collect();
        let whole = join(&speeches).unwrap().audio;
        for size in [1, 7, 45, 1_000] {
            let stream = stitched(AudioFormat::Wav, &answers, size).unwrap();
            assert_eq!(samples(&stream), &whole[WAV_HEADER..], "{answers:?}");
        }
    }
}

#[test]
fn a_wrong_length_far_from_the_end_costs_no_audio() {
    let long = vec![7_u8; MOST_HELD * 2];
    let answer = wav(8_000, &long, 100, b"");

    let stream = stitched(AudioFormat::Wav, &[answer], 4_096).unwrap();

    assert_eq!(samples(&stream), long);
}

#[test]
fn half_a_sample_at_the_end_of_an_answer_does_not_shift_the_next() {
    let answers = [b"aab".to_vec(), b"ccdd".to_vec()];

    for size in 1..5 {
        assert_eq!(stitched(PCM16, &answers, size).unwrap(), b"aaccdd");
    }
}

#[test]
fn another_layout_or_no_sound_is_an_answer_that_cannot_be_used() {
    let faster = wav(16_000, b"aa", 2, b"");
    let cases: [(&[Vec<u8>], &str); 5] = [
        (&[plain(b"aa"), faster], DIFFERENT_LAYOUT),
        (&[plain(b"aa"), plain(b"")], NO_SOUND),
        (&[plain(b"a")], NO_SOUND),
        (&[b"{\"error\": \"no\"}".to_vec()], UNREADABLE),
        (&[plain(b"aa")[..30].to_vec()], UNREADABLE),
    ];
    for (answers, message) in cases {
        let error = stitched(AudioFormat::Wav, answers, 10).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidResponse);
        assert_eq!(error.message(), message);
    }
}

#[test]
fn a_compressed_answer_is_sent_as_it_is_and_has_no_second() {
    let answer = b"ID3 anything".to_vec();

    let one = stitched(AudioFormat::Mp3, std::slice::from_ref(&answer), 5).unwrap();
    let two = stitched(AudioFormat::Mp3, &[answer.clone(), answer.clone()], 5).unwrap_err();

    assert_eq!(one, answer);
    assert_eq!(two.kind(), ErrorKind::UnsupportedFormat);
}

#[test]
fn a_failed_answer_leaves_nothing_behind() {
    let mut stitch = Stitch::new(AudioFormat::Wav);
    stitch.begin(AudioFormat::Wav).unwrap();
    stitch
        .push(Bytes::copy_from_slice(&plain(b"aa")[..20]))
        .unwrap();

    stitch.begin(AudioFormat::Wav).unwrap();
    let given = stitch.push(Bytes::from(plain(b"bbcc"))).unwrap().unwrap();

    assert_eq!(samples(&given), b"bbcc");
    assert_eq!(stitch.end().unwrap(), None);
    assert_eq!(stitch.seconds(), Some(2.0 / 8_000.0));
}
