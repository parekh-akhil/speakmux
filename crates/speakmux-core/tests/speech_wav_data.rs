//! Where the samples of a WAV file are: what a clip's length is measured from
//! and what is joined, whatever the lengths in its header say.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod speech_wav_common;

use std::time::Duration;

use speakmux_core::speech::{AudioFormat, ErrorKind, Speech, join, wav_duration};
use speech_wav_common::{
    MONO_16, Spec, canonical_samples, fmt_content, len32, seconds, speech, wav, wav_of,
};

const TEN_SECONDS: Duration = Duration::from_secs(10);

/// The 16-byte tail of the GUID of an EXTENSIBLE sub-format, after its tag.
const GUID_TAIL: [u8; 14] = [
    0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

/// The length of `count` frames of 24000 Hz audio.
fn frames(count: u64) -> Duration {
    Duration::from_nanos(count * 1_000_000_000 / 24_000)
}

/// A 24000 Hz mono 16-bit WAV file whose `fmt ` chunk is followed by
/// `chunks`.
fn mono_16(chunks: &[(&[u8; 4], u32, &[u8])]) -> Vec<u8> {
    let format = fmt_content(&MONO_16);
    let mut all = vec![(b"fmt ", len32(&format), format.as_slice())];
    all.extend_from_slice(chunks);
    wav_of(&all)
}

fn joined_samples(file: Vec<u8>) -> Vec<u8> {
    let joined = join(&[speech(file, AudioFormat::Wav)]).unwrap();
    canonical_samples(&joined.audio).to_vec()
}

fn refused(file: Vec<u8>) -> ErrorKind {
    let piece: Speech = speech(file, AudioFormat::Wav);
    join(&[piece]).unwrap_err().kind()
}

#[test]
fn a_data_length_of_zero_does_not_hide_the_samples() {
    let audio = seconds(10);
    let file = mono_16(&[(b"data", 0, &audio)]);

    assert_eq!(wav_duration(&file), Some(TEN_SECONDS));
    assert_eq!(joined_samples(file), audio);
}

#[test]
fn a_second_data_chunk_is_measured_and_joined() {
    let one = seconds(1);
    let nine = seconds(9);
    let file = mono_16(&[(b"data", len32(&one), &one), (b"data", len32(&nine), &nine)]);

    let measured = wav_duration(&file).unwrap();

    // Every byte after the first `data` header counts, the second header too.
    assert!(measured >= TEN_SECONDS, "{measured:?}");
    assert!(
        measured < TEN_SECONDS + Duration::from_millis(1),
        "{measured:?}"
    );
    assert_eq!(joined_samples(file), [one, nine].concat());
}

#[test]
fn a_data_length_shorter_than_the_samples_is_not_believed() {
    let audio = seconds(2);
    let file = mono_16(&[(b"data", 2, &audio)]);

    assert_eq!(wav_duration(&file), Some(Duration::from_secs(2)));
    assert_eq!(joined_samples(file), audio);
}

#[test]
fn a_note_after_the_samples_is_measured_but_not_joined() {
    let audio = [1, 0, 2, 0];
    let file = mono_16(&[(b"data", 4, &audio), (b"LIST", 4, b"INFO")]);

    assert_eq!(wav_duration(&file), Some(frames(8)));
    assert_eq!(joined_samples(file), audio);
}

#[test]
fn a_data_length_past_the_end_reads_the_bytes_there_are() {
    let file = mono_16(&[(b"data", 1_000, &[1, 0, 2, 0, 3])]);

    assert_eq!(wav_duration(&file), Some(frames(2)));
    assert_eq!(joined_samples(file), [1, 0, 2, 0]);
}

#[test]
fn samples_before_their_format_cannot_be_measured() {
    let audio = seconds(1);
    let format = fmt_content(&MONO_16);
    let file = wav_of(&[
        (b"data", len32(&audio), &audio),
        (b"fmt ", len32(&format), &format),
    ]);

    assert_eq!(wav_duration(&file), None);
    assert_eq!(refused(file), ErrorKind::InvalidResponse);
}

#[test]
fn only_formats_whose_layout_gives_the_length_are_measured() {
    let audio = [0u8; 96];
    for (tag, bits, length) in [(1, 16, frames(48)), (3, 32, frames(24)), (6, 8, frames(96))] {
        let spec = Spec {
            tag,
            bits,
            ..MONO_16
        };
        assert_eq!(
            wav_duration(&wav(&spec, &audio, false)),
            Some(length),
            "{tag}"
        );
    }
    let mu_law = Spec {
        tag: 7,
        bits: 8,
        ..MONO_16
    };
    assert_eq!(wav_duration(&wav(&mu_law, &audio, false)), Some(frames(96)));
    for tag in [0x55, 0x02, 0x11, 0x50, 0x0000] {
        let compressed = Spec { tag, ..MONO_16 };
        assert_eq!(
            wav_duration(&wav(&compressed, &audio, false)),
            None,
            "{tag:#x}"
        );
    }
}

/// The content of an EXTENSIBLE `fmt ` chunk for 24000 Hz mono 16-bit audio
/// whose sub-format has the tag `sub_tag`.
fn extensible(sub_tag: u16) -> Vec<u8> {
    let mut format = fmt_content(&Spec {
        tag: 0xFFFE,
        ..MONO_16
    });
    format.extend_from_slice(&22u16.to_le_bytes());
    format.extend_from_slice(&16u16.to_le_bytes());
    format.extend_from_slice(&4u32.to_le_bytes());
    format.extend_from_slice(&sub_tag.to_le_bytes());
    format.extend_from_slice(&GUID_TAIL);
    format
}

#[test]
fn an_extensible_format_is_measured_by_its_sub_format() {
    let audio = [0u8; 96];
    let file = |format: &[u8]| {
        wav_of(&[
            (b"fmt ", len32(format), format),
            (b"data", len32(&audio), &audio),
        ])
    };

    assert_eq!(wav_duration(&file(&extensible(1))), Some(frames(48)));
    assert_eq!(wav_duration(&file(&extensible(0x55))), None);
    assert_eq!(wav_duration(&file(&extensible(1)[..16])), None);
}

#[test]
fn a_block_align_that_does_not_fit_the_layout_cannot_be_measured() {
    let audio = [0u8; 96];
    for align in [0u16, 1, 4, 0xFFFF] {
        let mut format = fmt_content(&MONO_16);
        format[12..14].copy_from_slice(&align.to_le_bytes());
        let file = wav_of(&[
            (b"fmt ", len32(&format), &format),
            (b"data", len32(&audio), &audio),
        ]);

        assert_eq!(wav_duration(&file), None, "{align}");
    }
}

#[test]
fn a_piece_with_no_whole_frame_is_refused() {
    for file in [
        mono_16(&[(b"data", 0, &[])]),
        mono_16(&[(b"data", 1, &[7])]),
        mono_16(&[(b"data", u32::MAX, &[7])]),
        wav(&MONO_16, &[], false),
    ] {
        assert_eq!(refused(file), ErrorKind::InvalidResponse);
    }
}
