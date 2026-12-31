//! The audio of a session between the forms it comes and goes in: PCM as the
//! client sends and takes it, WAV as the models do.

use bytes::{BufMut, Bytes, BytesMut};
use speakmux_core::speech::Resampler;

/// The rate of the audio the gateway sends, in Hz: OpenAI's.
pub(super) const RATE: u32 = 24_000;

/// The bytes of a WAV header with nothing but a format and samples, which is
/// what the engine begins every WAV stream with.
const HEADER: usize = 44;

const UNREADABLE: &str = "the speech is not WAV audio with 16 bits a sample";

/// `samples`, mono PCM of 16 bits at `rate` Hz, as a WAV file.
pub(super) fn wav(samples: &[u8], rate: u32) -> Bytes {
    let length = u32::try_from(samples.len()).unwrap_or(u32::MAX - 36);
    let mut file = BytesMut::with_capacity(HEADER + samples.len());
    file.put_slice(b"RIFF");
    file.put_u32_le(length.saturating_add(36));
    file.put_slice(b"WAVEfmt ");
    file.put_u32_le(16);
    file.put_u16_le(1);
    file.put_u16_le(1);
    file.put_u32_le(rate);
    file.put_u32_le(rate.saturating_mul(2));
    file.put_u16_le(2);
    file.put_u16_le(16);
    file.put_slice(b"data");
    file.put_u32_le(length);
    file.put_slice(samples);
    file.freeze()
}

/// How long `bytes` of mono PCM of 16 bits at `rate` Hz play, in
/// milliseconds.
pub(super) fn millis(bytes: u64, rate: u32) -> u64 {
    bytes * 500 / u64::from(rate.max(1))
}

/// A WAV stream of the engine on its way to mono PCM at [`RATE`].
#[derive(Default)]
pub(super) struct Sound {
    /// The bytes of the header, then those of a frame that is not complete.
    cut: BytesMut,
    shape: Option<Shape>,
}

struct Shape {
    channels: usize,
    resampler: Option<Resampler>,
}

impl Sound {
    /// What `bytes`, the next of the stream, complete.
    pub(super) fn push(&mut self, bytes: &[u8]) -> Result<Bytes, &'static str> {
        self.cut.extend_from_slice(bytes);
        let shape = match &mut self.shape {
            Some(shape) => shape,
            None if self.cut.len() < HEADER => return Ok(Bytes::new()),
            None => {
                let header = self.cut.split_to(HEADER);
                self.shape.insert(Shape::of(&header).ok_or(UNREADABLE)?)
            }
        };
        let frame = shape.channels * 2;
        let whole = self.cut.len() - self.cut.len() % frame;
        let frames = self.cut.split_to(whole).freeze();
        let mono = if shape.channels == 1 {
            frames
        } else {
            mixed(&frames, frame)
        };
        Ok(match &mut shape.resampler {
            Some(resampler) => resampler.push(&mono),
            None => mono,
        })
    }

    /// The end of the audio.
    pub(super) fn end(&mut self) -> Bytes {
        self.shape
            .as_mut()
            .and_then(|shape| shape.resampler.as_mut())
            .map(Resampler::end)
            .unwrap_or_default()
    }
}

impl Shape {
    fn of(header: &[u8]) -> Option<Self> {
        let two = |at: usize| Some(u16::from_le_bytes(header.get(at..at + 2)?.try_into().ok()?));
        let rate = u32::from_le_bytes(header.get(24..28)?.try_into().ok()?);
        let (channels, bits) = (usize::from(two(22)?), two(34)?);
        let known = header.starts_with(b"RIFF") && header.get(36..40)? == b"data";
        (known && bits == 16 && channels > 0 && rate > 0).then(|| Self {
            channels,
            resampler: Resampler::new(rate, RATE),
        })
    }
}

/// The mean of the channels of `frames`, each of `frame` bytes.
fn mixed(frames: &[u8], frame: usize) -> Bytes {
    let mut out = BytesMut::with_capacity(frames.len() / frame * 2);
    for frame in frames.chunks_exact(frame) {
        let samples = frame
            .as_chunks::<2>()
            .0
            .iter()
            .map(|sample| i32::from(i16::from_le_bytes(*sample)));
        let count = i32::try_from(frame.len() / 2).unwrap_or(1).max(1);
        // The mean of values of 16 bits has 16 bits.
        out.put_i16_le(i16::try_from(samples.sum::<i32>() / count).unwrap_or_default());
    }
    out.freeze()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_a_wav_file() {
        let file = wav(&[0; 32_000], 16_000);
        let length = speakmux_core::speech::wav_duration(&file).unwrap();
        assert_eq!(length.as_millis(), 1_000);
    }

    #[test]
    fn speech_becomes_mono_at_the_rate_of_the_gateway() {
        for (rate, bytes) in [(24_000, 48_000), (16_000, 48_000), (48_000, 48_000)] {
            let second = vec![0; usize::try_from(rate).unwrap() * 2];
            let mut sound = Sound::default();
            let mut length = 0;
            for piece in wav(&second, rate).chunks(777) {
                length += sound.push(piece).unwrap().len();
            }
            length += sound.end().len();
            assert!(length.abs_diff(bytes) <= 4, "{rate}: {length}");
        }
    }

    #[test]
    fn two_channels_become_their_mean() {
        let mut file = wav(&[], RATE).to_vec();
        file[22] = 2;
        for sample in [100_i16, 300, -5, -5] {
            file.extend(sample.to_le_bytes());
        }
        let mono = Sound::default().push(&file).unwrap();
        assert_eq!(mono, [200_i16, -5].map(i16::to_le_bytes).concat());
    }

    #[test]
    fn what_is_not_wav_is_refused() {
        assert!(Sound::default().push(&[7; 60]).is_err());
    }
}
