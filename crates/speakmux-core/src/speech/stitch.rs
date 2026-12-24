//! Makes one stream of audio of the answers to one or more calls, while
//! they arrive: the counterpart of [`join`](super::join()) for audio that is
//! sent on before its end is known.

use bytes::{BufMut, Bytes, BytesMut};

use super::join::{
    DIFFERENT_LAYOUT, MIXED, NOT_JOINABLE, NOT_PCM, PCM16_FRAME, UNREADABLE, WAV_HEADER, invalid,
    open_header,
};
use super::wav::{self, Layout, PCM};
use super::{AudioFormat, ErrorKind, ProviderError, can_join};

/// The most bytes held while the header of a WAV answer is not complete, and
/// the most held after its samples to see whether they are notes.
const MOST_HELD: usize = 64 * 1024;

const NO_SOUND: &str = "the provider's audio holds no sound";

/// The audio of one stream.
///
/// The audio of each call is given with [`push`](Self::push) and ended with
/// [`end`](Self::end); both give what can be sent on.
///
/// - WAV: the first audio given is a 44-byte header with `0xFFFFFFFF` for
///   both lengths, which are not known, and samples. The header of each
///   answer is read and left out, as are notes after its samples, by the
///   rules of [`join`](super::join()). Every answer must be integer PCM of
///   one layout.
/// - 16-bit PCM: the samples of each answer.
/// - Any other format: the bytes as they are, of one answer only.
///
/// Samples are cut to whole frames, so an answer that ends inside a sample
/// does not shift the next one.
pub(crate) struct Stitch {
    format: AudioFormat,
    /// The layout of the first WAV answer.
    layout: Option<Layout>,
    /// Whether any audio was given.
    begun: bool,
    /// How many answers have ended.
    ended: usize,
    /// How many bytes of samples were given.
    samples: u64,
    part: Part,
    /// Whether the answer under way has given any audio.
    sounded: bool,
}

/// Where the answer under way stands.
enum Part {
    /// In the header of a WAV answer: what has arrived of it.
    Head(BytesMut),
    /// In the audio.
    Sound {
        /// The bytes of a frame that is not complete.
        cut: BytesMut,
        /// What the header says is still to come, when it says.
        left: Option<usize>,
        /// The length the header gave, when it gave one.
        length: usize,
    },
    /// After the length the header gave: what has arrived since, which is
    /// notes or more samples.
    After {
        cut: BytesMut,
        length: usize,
        held: BytesMut,
    },
}

impl Stitch {
    /// A stream of audio in `format`.
    pub(crate) fn new(format: AudioFormat) -> Self {
        Self {
            format,
            layout: None,
            begun: false,
            ended: 0,
            samples: 0,
            part: Part::start(format),
            sounded: false,
        }
    }

    /// Starts the audio of the next call, which is in `format`. What was
    /// held of an answer that failed is dropped.
    ///
    /// # Errors
    ///
    /// `InvalidResponse` for another format than the first, and
    /// `UnsupportedFormat` for a second answer in a format that cannot be
    /// joined.
    pub(crate) fn begin(&mut self, format: AudioFormat) -> Result<(), ProviderError> {
        if format != self.format {
            return Err(invalid(MIXED));
        }
        if self.ended > 0 && !can_join(format) {
            return Err(ProviderError::new(
                ErrorKind::UnsupportedFormat,
                NOT_JOINABLE,
            ));
        }
        self.part = Part::start(format);
        self.sounded = false;
        Ok(())
    }

    /// Takes the next `bytes` of the answer under way and gives what can be
    /// sent on, never empty.
    ///
    /// # Errors
    ///
    /// `InvalidResponse` when the answer is not WAV that can be read, is not
    /// integer PCM or has another layout than the one before it.
    pub(crate) fn push(&mut self, bytes: Bytes) -> Result<Option<Bytes>, ProviderError> {
        let audio = match self.format {
            AudioFormat::Wav => self.push_wav(bytes)?,
            AudioFormat::Pcm16 { .. } => self.push_samples(bytes),
            _ => bytes,
        };
        self.give(audio)
    }

    /// Ends the answer under way and gives what was held of it.
    ///
    /// # Errors
    ///
    /// `InvalidResponse` when the whole answer held no audio.
    pub(crate) fn end(&mut self) -> Result<Option<Bytes>, ProviderError> {
        let frame = self.frame();
        let audio = match std::mem::replace(&mut self.part, Part::start(self.format)) {
            Part::Head(_) => return Err(invalid(UNREADABLE)),
            Part::Sound { .. } => Bytes::new(),
            Part::After { cut, length, held } => after(cut, length, &held, frame),
        };
        let given = self.give(audio)?;
        if !self.sounded {
            return Err(invalid(NO_SOUND));
        }
        self.ended += 1;
        Ok(given)
    }

    /// How long the audio given so far plays, in seconds; `None` for a
    /// compressed format.
    pub(crate) fn seconds(&self) -> Option<f64> {
        let rate = match self.format {
            AudioFormat::Pcm16 { sample_rate } => sample_rate,
            AudioFormat::Wav => self.layout?.sample_rate,
            _ => return None,
        };
        let frame = u64::try_from(self.frame()).ok()?;
        // A count of frames a stream can hold fits an `f64`.
        Some((self.samples / frame) as f64 / f64::from(rate))
    }

    /// The bytes of one frame.
    fn frame(&self) -> usize {
        match (self.format, self.layout) {
            (AudioFormat::Wav, Some(layout)) => layout.frame_bytes(),
            (AudioFormat::Pcm16 { .. }, _) => PCM16_FRAME,
            _ => 1,
        }
    }

    /// `audio` as it is sent on, after the header when it is the first of a
    /// WAV stream; `None` when there is none.
    fn give(&mut self, audio: Bytes) -> Result<Option<Bytes>, ProviderError> {
        if audio.is_empty() {
            return Ok(None);
        }
        self.sounded = true;
        self.samples = self
            .samples
            .saturating_add(u64::try_from(audio.len()).unwrap_or(u64::MAX));
        if std::mem::replace(&mut self.begun, true) {
            return Ok(Some(audio));
        }
        let Some(layout) = self.layout else {
            return Ok(Some(audio));
        };
        let header = open_header(layout).map_err(invalid)?;
        let mut first = BytesMut::with_capacity(WAV_HEADER + audio.len());
        first.put_slice(&header);
        first.put_slice(&audio);
        Ok(Some(first.freeze()))
    }

    /// The samples `bytes` complete, in a WAV answer.
    fn push_wav(&mut self, bytes: Bytes) -> Result<Bytes, ProviderError> {
        let Part::Head(head) = &mut self.part else {
            return Ok(self.push_samples(bytes));
        };
        head.extend_from_slice(&bytes);
        let Some(wav) = wav::read(head) else {
            let other = head.len() >= 12 && (!head.starts_with(b"RIFF") || &head[8..12] != b"WAVE");
            if other || head.len() > MOST_HELD {
                return Err(invalid(UNREADABLE));
            }
            return Ok(Bytes::new());
        };
        if wav.layout.tag != PCM {
            return Err(invalid(NOT_PCM));
        }
        if self.layout.is_some_and(|layout| layout != wav.layout) {
            return Err(invalid(DIFFERENT_LAYOUT));
        }
        let samples = head.split_off(wav.data_start()).freeze();
        let left = wav.data_length();
        self.layout = Some(wav.layout);
        self.part = Part::Sound {
            cut: BytesMut::new(),
            left,
            length: left.unwrap_or(0),
        };
        Ok(self.push_samples(samples))
    }

    /// The whole frames `bytes` complete, in the audio of an answer or
    /// after it.
    fn push_samples(&mut self, bytes: Bytes) -> Bytes {
        let frame = self.frame();
        match &mut self.part {
            Part::Head(_) => Bytes::new(),
            Part::Sound { cut, left, length } => {
                let Some(more) = *left else {
                    return whole(cut, bytes, frame);
                };
                if bytes.len() <= more {
                    *left = Some(more - bytes.len());
                    return whole(cut, bytes, frame);
                }
                let mut samples = bytes;
                let held = samples.split_off(more);
                let given = whole(cut, samples, frame);
                self.part = Part::After {
                    cut: std::mem::take(cut),
                    length: *length,
                    held: BytesMut::new(),
                };
                join_two(given, self.push_samples(held))
            }
            Part::After { cut, held, .. } => {
                held.extend_from_slice(&bytes);
                if held.len() <= MOST_HELD {
                    return Bytes::new();
                }
                // Notes are never this long: the length was wrong.
                let mut cut = std::mem::take(cut);
                let given = whole(&mut cut, std::mem::take(held).freeze(), frame);
                self.part = Part::Sound {
                    cut,
                    left: None,
                    length: 0,
                };
                given
            }
        }
    }
}

impl Part {
    /// The start of an answer in `format`.
    fn start(format: AudioFormat) -> Self {
        if format == AudioFormat::Wav {
            return Self::Head(BytesMut::new());
        }
        Self::Sound {
            cut: BytesMut::new(),
            left: None,
            length: 0,
        }
    }
}

/// The whole frames of `cut` followed by `bytes`; the rest is left in `cut`.
fn whole(cut: &mut BytesMut, mut bytes: Bytes, frame: usize) -> Bytes {
    if !cut.is_empty() {
        cut.extend_from_slice(&bytes);
        bytes = std::mem::take(cut).freeze();
    }
    let rest = bytes.split_off(bytes.len() - bytes.len() % frame);
    cut.extend_from_slice(&rest);
    bytes
}

/// The samples in `held`, what followed the `length` bytes the header gave,
/// with `cut` before them.
fn after(mut cut: BytesMut, length: usize, held: &BytesMut, frame: usize) -> Bytes {
    let Some(runs) = wav::samples_after(length, held) else {
        return whole(&mut cut, Bytes::copy_from_slice(held), frame);
    };
    let mut samples = BytesMut::new();
    for run in runs {
        let run = &held[run];
        samples.extend_from_slice(&run[..run.len() - run.len() % frame]);
    }
    samples.freeze()
}

/// `one` followed by `other`, copied only when neither is empty.
fn join_two(one: Bytes, other: Bytes) -> Bytes {
    if other.is_empty() {
        return one;
    }
    if one.is_empty() {
        return other;
    }
    let mut both = BytesMut::with_capacity(one.len() + other.len());
    both.put_slice(&one);
    both.put_slice(&other);
    both.freeze()
}

#[cfg(test)]
#[path = "stitch_tests.rs"]
mod tests;
