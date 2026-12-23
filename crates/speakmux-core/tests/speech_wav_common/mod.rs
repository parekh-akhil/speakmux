//! Helpers shared by the tests that build WAV files to join and measure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses only some of the helpers.
#![allow(dead_code)]

use bytes::Bytes;
use speakmux_core::speech::{AudioFormat, Speech};

/// Groq's answer to a text-to-speech request for WAV: 24000 Hz, mono, 16-bit,
/// with `0xFFFFFFFF` as the length of the file and of its samples.
pub const GROQ_WAV: &[u8] =
    include_bytes!("../../../speakmux-providers/src/groq/recordings/tts_format_wav.body");

/// Where the samples of [`GROQ_WAV`] start.
pub const GROQ_DATA_START: usize = 78;

pub struct Spec {
    pub tag: u16,
    pub channels: u16,
    pub rate: u32,
    pub bits: u16,
}

pub const MONO_16: Spec = Spec {
    tag: 1,
    channels: 1,
    rate: 24_000,
    bits: 16,
};

pub fn fmt_chunk(spec: &Spec) -> Vec<u8> {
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
pub fn wav(spec: &Spec, samples: &[u8], streamed: bool) -> Vec<u8> {
    let note = b"LIST\x04\x00\x00\x00INFO".as_slice();
    let data_len = if streamed { u32::MAX } else { len32(samples) };
    let mut rest = [b"WAVE".as_slice(), &fmt_chunk(spec), note, b"data"].concat();
    rest.extend_from_slice(&data_len.to_le_bytes());
    rest.extend_from_slice(samples);
    let riff_len = if streamed { u32::MAX } else { len32(&rest) };
    [b"RIFF".as_slice(), &riff_len.to_le_bytes(), &rest].concat()
}

/// A WAV file of `chunks` after `WAVE`, each an id, the length its header
/// gives and its content.
pub fn wav_of(chunks: &[(&[u8; 4], u32, &[u8])]) -> Vec<u8> {
    let mut file = [b"RIFF".as_slice(), &u32::MAX.to_le_bytes(), b"WAVE"].concat();
    for (id, length, content) in chunks {
        file.extend_from_slice(*id);
        file.extend_from_slice(&length.to_le_bytes());
        file.extend_from_slice(content);
    }
    file
}

/// The content of a `fmt ` chunk, without its id and length.
pub fn fmt_content(spec: &Spec) -> Vec<u8> {
    fmt_chunk(spec)[8..].to_vec()
}

pub fn len32(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).unwrap()
}

/// `count` seconds of 24000 Hz mono 16-bit audio that is not silent.
pub fn seconds(count: usize) -> Vec<u8> {
    (0..count * 48_000)
        .map(|at| u8::try_from(at % 251).unwrap())
        .collect()
}

pub fn speech(audio: Vec<u8>, format: AudioFormat) -> Speech {
    Speech {
        provider_requests: Vec::new(),
        audio: Bytes::from(audio),
        format,
        ignored: Vec::new(),
        tokens: None,
    }
}

pub fn wav_speech(spec: &Spec, samples: &[u8], streamed: bool) -> Speech {
    speech(wav(spec, samples, streamed), AudioFormat::Wav)
}

pub fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// Checks `audio` is a canonical 44-byte-header WAV with real lengths and
/// returns its samples.
pub fn canonical_samples(audio: &[u8]) -> &[u8] {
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
