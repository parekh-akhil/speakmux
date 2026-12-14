//! Joining the audio of several pieces into one, and reading a WAV clip's length.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use bytes::Bytes;
use speakmux_core::speech::{AudioFormat, ErrorKind, Speech, can_join, join, wav_duration};

/// Groq's answer to a text-to-speech request for WAV: 24000 Hz, mono, 16-bit,
/// with `0xFFFFFFFF` as the length of the file and of its samples.
const GROQ_WAV: &[u8] =
    include_bytes!("../../speakmux-providers/src/groq/recordings/tts_format_wav.body");

/// Where the samples of [`GROQ_WAV`] start.
const GROQ_DATA_START: usize = 78;

struct Spec {
    tag: u16,
    channels: u16,
    rate: u32,
    bits: u16,
}

const MONO_16: Spec = Spec {
    tag: 1,
    channels: 1,
    rate: 24_000,
    bits: 16,
};

fn fmt_chunk(spec: &Spec) -> Vec<u8> {
    let align = spec.channels * spec.bits / 8;
    [
        b"fmt ".as_slice(),
        &16u32.to_le_bytes(),
        &spec.tag.to_le_bytes(),
        &spec.channels.to_le_bytes(),
        &spec.rate.to_le_bytes(),
        &(spec.rate * u32::from(align)).to_le_bytes(),
        &align.to_le_bytes(),
        &spec.bits.to_le_bytes(),
    ]
    .concat()
}

/// A WAV file with a note chunk before its samples. With `streamed` the file
/// and its samples give `0xFFFFFFFF` as their length.
fn wav(spec: &Spec, samples: &[u8], streamed: bool) -> Vec<u8> {
    let note = b"LIST\x04\x00\x00\x00INFO".as_slice();
    let data_len = if streamed {
        u32::MAX
    } else {
        u32::try_from(samples.len()).unwrap()
    };
    let mut rest = [b"WAVE".as_slice(), &fmt_chunk(spec), note, b"data"].concat();
    rest.extend_from_slice(&data_len.to_le_bytes());
    rest.extend_from_slice(samples);
    let riff_len = if streamed {
        u32::MAX
    } else {
        u32::try_from(rest.len()).unwrap()
    };
    [b"RIFF".as_slice(), &riff_len.to_le_bytes(), &rest].concat()
}

fn speech(audio: Vec<u8>, format: AudioFormat) -> Speech {
    Speech {
        audio: Bytes::from(audio),
        format,
    }
}

fn wav_speech(spec: &Spec, samples: &[u8], streamed: bool) -> Speech {
    speech(wav(spec, samples, streamed), AudioFormat::Wav)
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// Checks `audio` is a canonical 44-byte-header WAV with real lengths and
/// returns its samples.
fn canonical_samples(audio: &[u8]) -> &[u8] {
    assert_eq!(&audio[..4], b"RIFF");
    assert_eq!(&audio[8..16], b"WAVEfmt ");
    assert_eq!(u32_at(audio, 16), 16);
    assert_eq!(&audio[36..40], b"data");
    let data_len = usize::try_from(u32_at(audio, 40)).unwrap();
    let padded = data_len + data_len % 2;
    assert_eq!(audio.len(), 44 + padded);
    assert_eq!(usize::try_from(u32_at(audio, 4)).unwrap(), 36 + padded);
    &audio[44..44 + data_len]
}

#[test]
fn two_wav_pieces_give_one_wav_with_the_samples_in_order() {
    let first = wav_speech(&MONO_16, &[1, 0, 2, 0, 3, 0], false);
    let second = wav_speech(&MONO_16, &[4, 0, 5, 0], true);

    let joined = join(&[first, second]).unwrap();

    assert_eq!(joined.format, AudioFormat::Wav);
    let samples = canonical_samples(&joined.audio);
    assert_eq!(samples, [1, 0, 2, 0, 3, 0, 4, 0, 5, 0]);
    assert_eq!(samples.len() / 2, 3 + 2, "the sample count is the sum");
    assert_eq!(&joined.audio[20..36], fmt_chunk(&MONO_16)[8..].to_vec());
}

#[test]
fn groq_streamed_wav_is_read_and_the_joined_header_carries_real_lengths() {
    assert_eq!(u32_at(GROQ_WAV, 4), u32::MAX);
    let groq = speech(GROQ_WAV.to_vec(), AudioFormat::Wav);
    let samples = &GROQ_WAV[GROQ_DATA_START..];

    let joined = join(&[groq.clone(), groq]).unwrap();

    let joined_samples = canonical_samples(&joined.audio);
    assert_eq!(joined_samples.len(), 2 * samples.len());
    assert_eq!(&joined_samples[..samples.len()], samples);
    assert_eq!(&joined_samples[samples.len()..], samples);
    assert_ne!(u32_at(&joined.audio, 4), u32::MAX);
    assert_ne!(u32_at(&joined.audio, 40), u32::MAX);
}

#[test]
fn one_piece_comes_back_as_a_canonical_wav() {
    let joined = join(&[speech(GROQ_WAV.to_vec(), AudioFormat::Wav)]).unwrap();

    assert_eq!(
        canonical_samples(&joined.audio),
        &GROQ_WAV[GROQ_DATA_START..]
    );
}

#[test]
fn wav_pieces_that_differ_in_rate_channels_or_sample_size_are_refused() {
    let samples = [0u8; 8];
    let others = [
        Spec {
            rate: 16_000,
            ..MONO_16
        },
        Spec {
            channels: 2,
            ..MONO_16
        },
        Spec { bits: 8, ..MONO_16 },
    ];
    for other in &others {
        let pieces = [
            wav_speech(&MONO_16, &samples, false),
            wav_speech(other, &samples, false),
        ];

        let error = join(&pieces).unwrap_err();

        assert_eq!(error.kind(), ErrorKind::InvalidResponse);
        assert!(!error.to_string().is_empty());
    }
}

#[test]
fn a_wav_that_is_not_integer_pcm_is_refused() {
    let float = Spec {
        tag: 3,
        bits: 32,
        ..MONO_16
    };

    let error = join(&[wav_speech(&float, &[0; 8], false)]).unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
}

#[test]
fn a_partial_last_frame_is_dropped() {
    let joined = join(&[
        wav_speech(&MONO_16, &[1, 0, 2], true),
        wav_speech(&MONO_16, &[3, 0], false),
    ])
    .unwrap();

    assert_eq!(canonical_samples(&joined.audio), [1, 0, 3, 0]);
}

#[test]
fn an_odd_length_of_samples_is_padded() {
    let eight_bit = Spec { bits: 8, ..MONO_16 };

    let joined = join(&[
        wav_speech(&eight_bit, &[1, 2], false),
        wav_speech(&eight_bit, &[3], false),
    ])
    .unwrap();

    assert_eq!(canonical_samples(&joined.audio), [1, 2, 3]);
    assert_eq!(joined.audio.len(), 44 + 4);
}

#[test]
fn pcm_pieces_of_one_rate_are_concatenated() {
    let format = AudioFormat::Pcm16 {
        sample_rate: 24_000,
    };

    let joined = join(&[speech(vec![1, 0, 2, 0], format), speech(vec![3, 0], format)]).unwrap();

    assert_eq!(joined.format, format);
    assert_eq!(joined.audio.as_ref(), [1, 0, 2, 0, 3, 0]);
}

#[test]
fn pcm_pieces_of_different_rates_are_refused() {
    let error = join(&[
        speech(
            vec![1, 0],
            AudioFormat::Pcm16 {
                sample_rate: 24_000,
            },
        ),
        speech(
            vec![2, 0],
            AudioFormat::Pcm16 {
                sample_rate: 16_000,
            },
        ),
    ])
    .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
}

#[test]
fn any_other_format_is_refused() {
    for format in [
        AudioFormat::Mp3,
        AudioFormat::Flac,
        AudioFormat::Ogg,
        AudioFormat::Opus,
        AudioFormat::Webm,
        AudioFormat::M4a,
    ] {
        assert!(!can_join(format), "{format:?}");
        let pieces = [speech(vec![1, 2], format), speech(vec![3, 4], format)];

        let error = join(&pieces).unwrap_err();

        assert_eq!(error.kind(), ErrorKind::UnsupportedFormat, "{format:?}");
    }
    assert!(can_join(AudioFormat::Wav));
    assert!(can_join(AudioFormat::Pcm16 { sample_rate: 8_000 }));
}

#[test]
fn a_mix_of_formats_or_no_pieces_is_refused() {
    let pcm = speech(
        vec![1, 0],
        AudioFormat::Pcm16 {
            sample_rate: 24_000,
        },
    );
    let wav = wav_speech(&MONO_16, &[1, 0], false);

    assert_eq!(
        join(&[wav, pcm]).unwrap_err().kind(),
        ErrorKind::InvalidResponse
    );
    assert_eq!(join(&[]).unwrap_err().kind(), ErrorKind::InvalidResponse);
}

#[test]
fn the_error_message_holds_no_audio() {
    let marker = b"SECRET-AUDIO-MARKER";
    let broken = speech(marker.to_vec(), AudioFormat::Wav);

    let error = join(&[broken]).unwrap_err();

    assert!(!error.to_string().contains("SECRET"));
    assert!(!format!("{error:?}").contains("SECRET"));
}

#[test]
fn truncated_or_lying_wav_headers_are_refused_without_a_panic() {
    let whole = wav(&MONO_16, &[1, 0, 2, 0], false);
    let mut lying_data = whole.clone();
    let data_len_at = whole.len() - 4 - 4;
    lying_data[data_len_at..data_len_at + 4].copy_from_slice(&1_000u32.to_le_bytes());
    let mut lying_note = whole.clone();
    lying_note[40..44].copy_from_slice(&(u32::MAX - 1).to_le_bytes());
    let mut zero_channels = whole.clone();
    zero_channels[22..24].copy_from_slice(&0u16.to_le_bytes());
    for cut in 0..whole.len() - 4 {
        let piece = speech(whole[..cut].to_vec(), AudioFormat::Wav);
        assert!(join(&[piece]).is_err(), "cut at {cut}");
        assert_eq!(wav_duration(&whole[..cut]), None, "cut at {cut}");
    }
    for (what, file) in [
        ("samples longer than the file", &lying_data),
        ("a note longer than the file", &lying_note),
        ("no channels", &zero_channels),
    ] {
        let piece = speech(file.clone(), AudioFormat::Wav);
        assert!(join(&[piece]).is_err(), "{what}");
        assert_eq!(wav_duration(file), None, "{what}");
    }
}

#[test]
fn generated_garbage_never_panics() {
    let mut state: u64 = 0x5eed;
    let whole = wav(&MONO_16, &[1, 0, 2, 0, 3, 0], false);
    for _ in 0..5_000 {
        let mut file = whole.clone();
        for _ in 0..3 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let at = usize::try_from(state >> 33).unwrap() % file.len();
            file[at] = u8::try_from((state >> 20) & 0xff).unwrap();
        }
        let _ = wav_duration(&file);
        let _ = join(&[speech(file, AudioFormat::Wav)]);
    }
}

#[test]
fn a_wav_clip_length_comes_from_its_header() {
    let one_second = vec![0u8; 48_000];
    let stereo = Spec {
        channels: 2,
        rate: 8_000,
        ..MONO_16
    };

    assert_eq!(
        wav_duration(&wav(&MONO_16, &one_second, false)),
        Some(Duration::from_secs(1))
    );
    assert_eq!(
        wav_duration(&wav(&MONO_16, &one_second[..12_000], true)),
        Some(Duration::from_millis(250))
    );
    assert_eq!(
        wav_duration(&wav(&stereo, &[0; 32], false)),
        Some(Duration::from_millis(1))
    );
    assert_eq!(wav_duration(b"not a wav file at all"), None);
}

#[test]
fn groq_wav_clip_length_is_read_through_the_unknown_length() {
    let frames = u64::try_from(GROQ_WAV.len() - GROQ_DATA_START).unwrap() / 2;
    let expected = Duration::from_nanos(frames * 1_000_000_000 / 24_000);

    assert_eq!(wav_duration(GROQ_WAV), Some(expected));
}
