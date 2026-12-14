//! Joins the audio of the pieces a long text was spoken in.

use bytes::{BufMut, Bytes, BytesMut};

use super::wav::{self, Layout, PCM};
use super::{AudioFormat, ErrorKind, ProviderError, Speech};

/// The length of the header [`join`] writes before the samples of a WAV file.
const WAV_HEADER: usize = 44;

/// The bytes of a `fmt ` chunk's content for integer PCM.
const FORMAT_LENGTH: u32 = 16;

/// What the length after `RIFF` counts besides the samples: `WAVE`, the
/// `fmt ` chunk and the header of the `data` chunk.
const RIFF_OVERHEAD: u32 = 36;

/// Bytes in one frame of [`AudioFormat::Pcm16`]: one 16-bit sample.
const PCM16_FRAME: usize = 2;

const NO_PIECES: &str = "there is no audio to join";
const MIXED: &str = "the pieces of audio differ in format";
const NOT_JOINABLE: &str = "audio in this format cannot be joined";
const UNREADABLE: &str = "a piece of WAV audio has a header that cannot be read";
const NOT_PCM: &str = "a piece of WAV audio is not integer PCM";
const DIFFERENT_LAYOUT: &str = "the pieces of audio differ in sample rate, channels or sample size";
const TOO_LONG: &str = "the joined audio is too long for a WAV file";

/// Whether [`join`] can join audio in `format`: WAV and 16-bit PCM can be
/// joined, compressed formats cannot.
pub fn can_join(format: AudioFormat) -> bool {
    matches!(format, AudioFormat::Wav | AudioFormat::Pcm16 { .. })
}

/// Joins the audio of `pieces`, in order, into one [`Speech`].
///
/// WAV pieces must all be integer PCM of one sample rate, channel count and
/// sample size. Each header is read as [`wav_duration`](super::wav_duration)
/// reads it, so a `data` length of `0xFFFFFFFF` (a streamed answer) runs to the end
/// of the piece. The result is one WAV file with a 44-byte header that gives
/// the real lengths, followed by the samples of every piece; a last frame a
/// piece cut short is dropped, and an odd number of sample bytes is padded
/// with one zero byte, as RIFF requires. Notes such as `LIST` chunks are not
/// kept.
///
/// [`AudioFormat::Pcm16`] pieces must all have one sample rate; their bytes
/// are concatenated, each without a trailing odd byte (half a sample).
///
/// # Errors
///
/// Returns a [`ProviderError`] with a fixed message that holds none of the
/// audio:
///
/// - of kind [`ErrorKind::UnsupportedFormat`] when the pieces are in a format
///   [`can_join`] refuses;
/// - of kind [`ErrorKind::InvalidResponse`] when there are no pieces, the
///   pieces differ in format (for PCM, in sample rate), a WAV header cannot
///   be read, a WAV piece is not integer PCM, WAV pieces differ in sample
///   rate, channels or sample size, or the joined samples do not fit the
///   32-bit lengths of a WAV file.
pub fn join(pieces: &[Speech]) -> Result<Speech, ProviderError> {
    let first = pieces.first().ok_or_else(|| invalid(NO_PIECES))?.format;
    if pieces.iter().any(|piece| piece.format != first) {
        return Err(invalid(MIXED));
    }
    match first {
        AudioFormat::Wav => join_wav(pieces),
        AudioFormat::Pcm16 { .. } => Ok(join_pcm(pieces, first)),
        _ => Err(ProviderError::new(
            ErrorKind::UnsupportedFormat,
            NOT_JOINABLE,
        )),
    }
}

fn invalid(message: &'static str) -> ProviderError {
    ProviderError::new(ErrorKind::InvalidResponse, message)
}

fn join_pcm(pieces: &[Speech], format: AudioFormat) -> Speech {
    let whole = |piece: &Speech| piece.audio.len() - piece.audio.len() % PCM16_FRAME;
    let mut audio = BytesMut::with_capacity(pieces.iter().map(whole).sum());
    for piece in pieces {
        audio.put_slice(&piece.audio[..whole(piece)]);
    }
    Speech {
        audio: audio.freeze(),
        format,
    }
}

fn join_wav(pieces: &[Speech]) -> Result<Speech, ProviderError> {
    let mut read = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let wav = wav::read(&piece.audio).ok_or_else(|| invalid(UNREADABLE))?;
        if wav.layout.tag != PCM {
            return Err(invalid(NOT_PCM));
        }
        read.push((piece, wav));
    }
    let layout = read
        .first()
        .map(|(_, wav)| wav.layout)
        .ok_or_else(|| invalid(NO_PIECES))?;
    if read.iter().any(|(_, wav)| wav.layout != layout) {
        return Err(invalid(DIFFERENT_LAYOUT));
    }
    let data_len = read
        .iter()
        .try_fold(0usize, |sum, (_, wav)| sum.checked_add(wav.samples.len()))
        .ok_or_else(|| invalid(TOO_LONG))?;
    let header = header(layout, data_len).ok_or_else(|| invalid(TOO_LONG))?;
    let mut audio = BytesMut::with_capacity(WAV_HEADER + data_len + data_len % 2);
    audio.put_slice(&header);
    for (piece, wav) in &read {
        audio.put_slice(&piece.audio[wav.samples.clone()]);
    }
    if data_len % 2 == 1 {
        audio.put_u8(0);
    }
    Ok(Speech {
        audio: Bytes::from(audio),
        format: AudioFormat::Wav,
    })
}

/// The 44-byte header of a WAV file of integer PCM in `layout` with
/// `data_len` bytes of samples, or `None` when a length or the byte rate does
/// not fit its 32-bit field.
fn header(layout: Layout, data_len: usize) -> Option<Vec<u8>> {
    let data = u32::try_from(data_len).ok()?;
    let riff = data.checked_add(data % 2)?.checked_add(RIFF_OVERHEAD)?;
    let frame = u16::try_from(layout.frame_bytes()).ok()?;
    let byte_rate = layout.sample_rate.checked_mul(u32::from(frame))?;
    let mut header = Vec::with_capacity(WAV_HEADER);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&riff.to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&FORMAT_LENGTH.to_le_bytes());
    header.extend_from_slice(&PCM.to_le_bytes());
    header.extend_from_slice(&layout.channels.to_le_bytes());
    header.extend_from_slice(&layout.sample_rate.to_le_bytes());
    header.extend_from_slice(&byte_rate.to_le_bytes());
    header.extend_from_slice(&frame.to_le_bytes());
    header.extend_from_slice(&layout.bits_per_sample.to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&data.to_le_bytes());
    Some(header)
}

#[cfg(test)]
mod tests {
    //! The size limits of the header [`join`] writes, which a test of `join`
    //! itself could reach only with gigabytes of audio.

    use super::{Layout, PCM, WAV_HEADER, header};

    const MONO_16: Layout = Layout {
        tag: PCM,
        channels: 1,
        sample_rate: 24_000,
        bits_per_sample: 16,
    };

    #[test]
    fn the_header_is_44_bytes_with_real_lengths() {
        let written = header(MONO_16, 10);

        assert_eq!(written.as_ref().map(Vec::len), Some(WAV_HEADER));
        let written = written.unwrap_or_default();
        assert_eq!(&written[4..8], &46u32.to_le_bytes());
        assert_eq!(&written[40..44], &10u32.to_le_bytes());
    }

    #[test]
    fn samples_that_do_not_fit_a_wav_length_are_refused() {
        let largest = usize::try_from(u32::MAX - 37).unwrap_or(0);

        assert!(header(MONO_16, largest).is_some());
        for over in [largest + 1, largest + 2, largest + 37, largest + 38] {
            assert!(header(MONO_16, over).is_none(), "{over}");
        }
    }

    #[test]
    fn a_byte_rate_that_does_not_fit_is_refused() {
        let fast = Layout {
            channels: 2,
            sample_rate: u32::MAX,
            ..MONO_16
        };

        assert!(header(fast, 4).is_none());
    }
}
