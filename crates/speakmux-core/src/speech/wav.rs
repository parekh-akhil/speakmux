//! Reads the header of a WAV file: how its samples are laid out and where
//! they are.
//!
//! A WAV file is `RIFF`, a length, `WAVE`, then a row of chunks, each an id,
//! a length and its content (padded to an even length). `fmt ` describes the
//! samples and `data` holds them. Every chunk before the first `data` chunk
//! must fit in the file. The length of the `data` chunk is not trusted:
//! a server that streams its answer writes `0xFFFFFFFF` or `0` there, and
//! decoders play every byte after it anyway, so the samples are taken to run
//! to the end of the file unless what follows them is shown to be other
//! chunks. The length after `RIFF` is not used either.

use std::iter;
use std::ops::Range;
use std::time::Duration;

/// The format tag of integer PCM.
pub(super) const PCM: u16 = 1;

/// Format tags whose samples are a fixed number of bytes each, so their
/// layout gives a clip's length: integer PCM, IEEE float, A-law and µ-law.
const MEASURABLE: [u16; 4] = [PCM, 3, 6, 7];

/// The format tag that names its real format in a sub-format GUID.
const EXTENSIBLE: u16 = 0xFFFE;

/// The shortest `fmt ` chunk of [`EXTENSIBLE`], and where in it the tag of
/// the sub-format starts.
const SHORTEST_EXTENSIBLE: usize = 40;
const SUB_FORMAT_AT: usize = 24;

/// The id and length that start every chunk.
const CHUNK_HEADER: usize = 8;

/// The shortest `fmt ` chunk: the format tag, channels, sample rate, byte
/// rate, block alignment and bits per sample.
const SHORTEST_FORMAT: usize = 16;

/// `data` lengths that say the length is not known: what a server that
/// streams its answer writes.
const UNKNOWN_LENGTHS: [u32; 2] = [0, u32::MAX];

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

/// The header of a WAV file, up to its first `data` chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Wav {
    /// How the samples are laid out.
    pub(super) layout: Layout,
    /// Whether the layout gives the clip's length: the format, or for
    /// [`EXTENSIBLE`] its sub-format, is one of [`MEASURABLE`], and the block
    /// alignment is one frame.
    measurable: bool,
    /// Where the content of the first `data` chunk starts.
    data_start: usize,
    /// Where that content ends by its length, or `None` when the length says
    /// it is not known.
    data_end: Option<usize>,
}

/// Reads the header of the WAV file `bytes`.
///
/// It is `None` when `bytes` is not a WAV file that can be read with
/// certainty: it does not start with `RIFF` and `WAVE`; a chunk header is cut
/// short; a chunk before the first `data` chunk says it is longer than the
/// file; there is no `data` chunk, no `fmt ` chunk before it, or two `fmt `
/// chunks before it; or the `fmt ` chunk is shorter than 16 bytes, gives no
/// channels, a sample rate of zero, or bits per sample that are not a whole
/// number of bytes.
pub(super) fn read(bytes: &[u8]) -> Option<Wav> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut format = None;
    let mut start: usize = 12;
    loop {
        let (id, length, content) = chunk_header(bytes, start)?;
        if id == b"data" {
            let (layout, measurable) = format?;
            let data_end = if UNKNOWN_LENGTHS.contains(&length) {
                None
            } else {
                Some(content.checked_add(usize::try_from(length).ok()?)?)
            };
            return Some(Wav {
                layout,
                measurable,
                data_start: content,
                data_end,
            });
        }
        let end = content.checked_add(usize::try_from(length).ok()?)?;
        let body = bytes.get(content..end)?;
        if id == b"fmt " {
            if format.is_some() {
                return None;
            }
            format = Some(parse_format(body)?);
        }
        start = end.checked_add(usize::from(length % 2 == 1))?;
    }
}

/// The id, length and content start of the chunk at `start`, or `None` when
/// its header is cut short.
fn chunk_header(bytes: &[u8], start: usize) -> Option<(&[u8], u32, usize)> {
    let content = start.checked_add(CHUNK_HEADER)?;
    let (id, length) = bytes.get(start..content)?.split_at(4);
    Some((id, u32::from_le_bytes(length.try_into().ok()?), content))
}

/// Reads the numbers of a `fmt ` chunk, refusing ones that describe no
/// audio, and whether they give a clip's length.
fn parse_format(body: &[u8]) -> Option<(Layout, bool)> {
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
    if !sound {
        return None;
    }
    let encoding = if layout.tag == EXTENSIBLE && body.len() >= SHORTEST_EXTENSIBLE {
        u16_at(SUB_FORMAT_AT)
    } else {
        Some(layout.tag)
    };
    let one_frame = u16_at(12).map(usize::from) == Some(layout.frame_bytes());
    let measurable = one_frame && encoding.is_some_and(|tag| MEASURABLE.contains(&tag));
    Some((layout, measurable))
}

impl Wav {
    /// Where the content of the first `data` chunk starts.
    pub(super) fn data_start(&self) -> usize {
        self.data_start
    }

    /// The length the first `data` chunk gives, or `None` when it says that
    /// it is not known.
    pub(super) fn data_length(&self) -> Option<usize> {
        self.data_end.map(|end| end - self.data_start)
    }

    /// The runs of `bytes`, the file this header was read from, that hold
    /// samples, each cut to whole frames.
    ///
    /// The samples run from the start of the first `data` chunk's content to
    /// the end of the file, whatever its length says, with one exception:
    /// when the length is known and ends inside the file, and every byte
    /// after it (and its pad byte) reads as a row of whole chunks that fits
    /// the file exactly, those chunks are not samples, except the content of
    /// any further `data` chunk. A chunk id is four printable ASCII
    /// characters; a further `data` chunk whose length is not known runs to
    /// the end of the file; the last chunk may lack its pad byte.
    pub(super) fn sample_runs(&self, bytes: &[u8]) -> Vec<Range<usize>> {
        let end = bytes.len();
        let known = self.data_end.filter(|&data_end| data_end < end);
        let runs: Option<Vec<_>> = known.and_then(|data_end| {
            let later = samples_after(data_end - self.data_start, &bytes[data_end..])?;
            let later = later
                .into_iter()
                .map(|run| run.start + data_end..run.end + data_end);
            Some(iter::once(self.data_start..data_end).chain(later).collect())
        });
        runs.unwrap_or_else(|| iter::once(self.data_start..end).collect())
            .into_iter()
            .map(|run| self.whole_frames(run))
            .collect()
    }

    fn whole_frames(&self, run: Range<usize>) -> Range<usize> {
        let length = run.len();
        run.start..run.end - length % self.layout.frame_bytes()
    }
}

/// The runs of `rest`, what follows a `data` chunk of `length` bytes, that
/// hold samples, by the rule of [`Wav::sample_runs`]; `None` when `rest` is
/// not a row of chunks, so all of it is samples.
pub(super) fn samples_after(length: usize, rest: &[u8]) -> Option<Vec<Range<usize>>> {
    later_data(rest, length % 2)
}

/// The contents of the `data` chunks in a row of chunks from `start` to the
/// end of `bytes`, or `None` when the bytes are not such a row.
fn later_data(bytes: &[u8], mut start: usize) -> Option<Vec<Range<usize>>> {
    let mut found = Vec::new();
    while start < bytes.len() {
        let (id, length, content) = chunk_header(bytes, start)?;
        if !id.iter().all(|&b| b.is_ascii_graphic() || b == b' ') {
            return None;
        }
        let data = id == b"data";
        let end = if data && UNKNOWN_LENGTHS.contains(&length) {
            bytes.len()
        } else {
            content.checked_add(usize::try_from(length).ok()?)?
        };
        if end > bytes.len() {
            return None;
        }
        if data {
            found.push(content..end);
        }
        start = end.checked_add(usize::from(length % 2 == 1))?;
    }
    Some(found)
}

/// The rate and the samples of a WAV file of mono 16-bit PCM whose samples
/// are in one piece; `None` for any other.
#[cfg(feature = "testkit")]
pub(crate) fn wav_pcm(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let wav = read(bytes)?;
    let layout = wav.layout;
    let runs = wav.sample_runs(bytes);
    let [run] = runs.as_slice() else {
        return None;
    };
    (layout.tag == PCM && layout.channels == 1 && layout.bits_per_sample == 16)
        .then(|| Some((layout.sample_rate, bytes.get(run.clone())?)))
        .flatten()
}

/// How long the WAV clip `bytes` plays at most, from its header: the whole
/// frames in every byte from the start of the first `data` chunk's content
/// to the end of the file, divided by the sample rate, rounded down to the
/// nanosecond.
///
/// The length the `data` chunk gives is not used, so no header can make a
/// clip look shorter than its bytes: a decoder may play all of them. Chunks
/// after the samples count as samples here, which only makes the length an
/// upper bound. The samples are not decoded.
///
/// It is `None` when the length cannot be measured; a limits check must then
/// refuse the clip, since a `None` is not a short clip. That is when `bytes`
/// is not a WAV file whose header can be read with certainty (it does not
/// start with `RIFF` and `WAVE`; a chunk header is cut short; a chunk before
/// the first `data` chunk says it is longer than the file; there is no
/// `data` chunk, or not exactly one `fmt ` chunk before it; or the `fmt `
/// chunk is shorter than 16 bytes, gives no channels, a sample rate of zero,
/// or bits per sample that are not a whole number of bytes), and also when
/// the format is not one whose samples are a fixed size (integer PCM, IEEE
/// float, A-law, µ-law, or EXTENSIBLE with one of those as its sub-format),
/// or when the block alignment is not one frame (channels times bytes per
/// sample).
pub fn wav_duration(bytes: &[u8]) -> Option<Duration> {
    let wav = read(bytes)?;
    if !wav.measurable {
        return None;
    }
    let length = bytes.len().checked_sub(wav.data_start)?;
    let frames = u64::try_from(length / wav.layout.frame_bytes()).ok()?;
    let rate = u64::from(wav.layout.sample_rate);
    let nanos = (frames % rate) * 1_000_000_000 / rate;
    Some(Duration::new(frames / rate, u32::try_from(nanos).ok()?))
}
