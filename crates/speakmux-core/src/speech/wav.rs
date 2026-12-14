//! Reads the header of a WAV file: how its samples are laid out and where
//! they are.
//!
//! A WAV file is `RIFF`, a length, `WAVE`, then a row of chunks, each an id,
//! a length and its content (padded to an even length). `fmt ` describes the
//! samples and `data` holds them. Every length is held to the file, with one
//! exception: a `data` chunk whose length is `0xFFFFFFFF` was written by a
//! server that streamed the file before it knew its size, and its samples run
//! to the end of the file. The length after `RIFF` is not used, since a
//! streamed file gives `0xFFFFFFFF` there too.

use std::ops::Range;
use std::time::Duration;

/// The format tag of integer PCM.
pub(super) const PCM: u16 = 1;

/// The id and length that start every chunk.
const CHUNK_HEADER: usize = 8;

/// The shortest `fmt ` chunk: the format tag, channels, sample rate, byte
/// rate, block alignment and bits per sample.
const SHORTEST_FORMAT: usize = 16;

/// What a streamed file gives as the length of its samples: not known.
const UNKNOWN_LENGTH: u32 = u32::MAX;

/// How the samples of a WAV file are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Layout {
    /// The format tag; [`PCM`] for integer PCM.
    pub(super) tag: u16,
    /// Interleaved channels, at least one.
    pub(super) channels: u16,
    /// Frames per second, at least one.
    pub(super) sample_rate: u32,
    /// Bits in one sample of one channel: a whole number of bytes, at least one.
    pub(super) bits_per_sample: u16,
}

impl Layout {
    /// Bytes in one frame, one sample of every channel; at least one.
    pub(super) fn frame_bytes(&self) -> usize {
        usize::from(self.channels) * usize::from(self.bits_per_sample / 8)
    }
}

/// A WAV file's layout and where its samples are, in whole frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Wav {
    /// How the samples are laid out.
    pub(super) layout: Layout,
    /// The bytes of the file that hold the samples. A last frame the file cut
    /// short is left out.
    pub(super) samples: Range<usize>,
}

/// Reads the header of the WAV file `bytes`.
///
/// It is `None` when `bytes` is not a WAV file that can be read with
/// certainty: it does not start with `RIFF` and `WAVE`; a chunk header is cut
/// short; a chunk other than a streamed `data` chunk says it is longer than
/// the file; there is no `data` chunk, no `fmt ` chunk before it, or two
/// `fmt ` chunks before it; or the `fmt ` chunk is shorter than 16 bytes,
/// gives no channels, a sample rate of zero, or bits per sample that are not
/// a whole number of bytes. Chunks after the `data` chunk are not read.
pub(super) fn read(bytes: &[u8]) -> Option<Wav> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut layout = None;
    let mut start: usize = 12;
    loop {
        let header = bytes.get(start..start.checked_add(CHUNK_HEADER)?)?;
        let (id, length) = header.split_at(4);
        let length = u32::from_le_bytes(length.try_into().ok()?);
        let content = start + CHUNK_HEADER;
        if id == b"data" {
            let end = if length == UNKNOWN_LENGTH {
                bytes.len()
            } else {
                content.checked_add(usize::try_from(length).ok()?)?
            };
            return whole_frames(layout?, content, end, bytes.len());
        }
        let end = content.checked_add(usize::try_from(length).ok()?)?;
        let body = bytes.get(content..end)?;
        if id == b"fmt " {
            if layout.is_some() {
                return None;
            }
            layout = Some(parse_format(body)?);
        }
        start = end.checked_add(usize::try_from(length % 2).ok()?)?;
    }
}

/// The samples from `content` to `end` in whole frames, or `None` when `end`
/// passes `file_len`.
fn whole_frames(layout: Layout, content: usize, end: usize, file_len: usize) -> Option<Wav> {
    if end > file_len {
        return None;
    }
    let length = end - content;
    let whole = length - length % layout.frame_bytes();
    Some(Wav {
        layout,
        samples: content..content + whole,
    })
}

/// Reads the numbers of a `fmt ` chunk, refusing ones that describe no audio.
fn parse_format(body: &[u8]) -> Option<Layout> {
    if body.len() < SHORTEST_FORMAT {
        return None;
    }
    let u16_at = |at: usize| Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?));
    let layout = Layout {
        tag: u16_at(0)?,
        channels: u16_at(2)?,
        sample_rate: u32::from_le_bytes(body.get(4..8)?.try_into().ok()?),
        bits_per_sample: u16_at(14)?,
    };
    let sound = layout.channels > 0
        && layout.sample_rate > 0
        && layout.bits_per_sample > 0
        && layout.bits_per_sample.is_multiple_of(8);
    sound.then_some(layout)
}

/// How long the WAV clip `bytes` plays, from its header: the whole frames of
/// its samples divided by its sample rate, rounded down to the nanosecond.
///
/// A `data` chunk whose length is `0xFFFFFFFF`, as a server that streams its
/// answer writes, runs to the end of the file. The samples are not decoded,
/// and any format tag is accepted, since the length depends only on the
/// layout.
///
/// It is `None` when `bytes` is not a WAV file whose header can be read with
/// certainty: it does not start with `RIFF` and `WAVE`; a chunk header is cut
/// short; a chunk other than a streamed `data` chunk says it is longer than
/// the file; there is no `data` chunk or not exactly one `fmt ` chunk before
/// it; or the `fmt ` chunk is shorter than 16 bytes, gives no channels, a
/// sample rate of zero, or bits per sample that are not a whole number of
/// bytes.
pub fn wav_duration(bytes: &[u8]) -> Option<Duration> {
    let wav = read(bytes)?;
    let frames = u64::try_from(wav.samples.len() / wav.layout.frame_bytes()).ok()?;
    let rate = u64::from(wav.layout.sample_rate);
    let nanos = (frames % rate) * 1_000_000_000 / rate;
    Some(Duration::new(frames / rate, u32::try_from(nanos).ok()?))
}
