//! Joins the audio of the pieces a long text was spoken in.

use std::collections::BTreeSet;

use bytes::{BufMut, Bytes, BytesMut};

use super::wav::{self, Layout, PCM};
use super::{AudioFormat, ErrorKind, ProviderError, Speech, Tokens, TtsField};

/// The length of the header [`join`] writes before the samples of a WAV file.
pub(super) const WAV_HEADER: usize = 44;

/// The bytes of a `fmt ` chunk's content for integer PCM.
const FORMAT_LENGTH: u32 = 16;

/// What the length after `RIFF` counts besides the samples: `WAVE`, the
/// `fmt ` chunk and the header of the `data` chunk.
const RIFF_OVERHEAD: u32 = 36;

/// Bytes in one frame of [`AudioFormat::Pcm16`]: one 16-bit sample.
pub(super) const PCM16_FRAME: usize = 2;

const NO_PIECES: &str = "there is no audio to join";
pub(super) const MIXED: &str = "the pieces of audio differ in format";
pub(super) const NOT_JOINABLE: &str = "audio in this format cannot be joined";
pub(super) const UNREADABLE: &str = "a piece of WAV audio has a header that cannot be read";
pub(super) const NOT_PCM: &str = "a piece of WAV audio is not integer PCM";
pub(super) const DIFFERENT_LAYOUT: &str =
    "the pieces of audio differ in sample rate, channels or sample size";
const NO_FRAMES: &str = "a piece of WAV audio holds no whole frame of samples";
const TOO_LONG: &str = "the joined audio is too long for a WAV file";
const TOO_WIDE: &str = "the audio layout is too wide to write as WAV";

/// Whether [`join`] can join audio in `format`: WAV and 16-bit PCM can be
/// joined, compressed formats cannot.
pub fn can_join(format: AudioFormat) -> bool {
    matches!(format, AudioFormat::Wav | AudioFormat::Pcm16 { .. })
}

/// Joins the audio of `pieces`, in order, into one [`Speech`].
///
/// WAV pieces must all be integer PCM of one sample rate, channel count and
/// sample size, and each must hold at least one whole frame. The length a
/// piece's `data` chunk gives is not trusted, so no audio a decoder would
/// play is left out: the samples run from the start of the first `data`
/// chunk's content to the end of the piece, as
/// [`wav_duration`](super::wav_duration) measures them, except that when the
/// length is known (neither `0` nor `0xFFFFFFFF`) and every byte after it
/// reads as a row of whole chunks that fits the piece exactly, those chunks
/// are left out, all but the content of any further `data` chunk. Each run of
/// samples is cut to whole frames.
///
/// The result is one WAV file with a 44-byte header that gives the real
/// lengths, followed by the samples of every piece in order; an odd number of
/// sample bytes is padded with one zero byte, as RIFF requires. Notes such as
/// `LIST` chunks are not kept.
///
/// The joined speech ignored every field one of the pieces ignored
/// ([`Speech::ignored`]), each once. Its tokens are those of every piece
/// added, when every piece has them ([`Tokens::total`]), and the ids of its
/// calls are those of every piece in order ([`Speech::provider_requests`]).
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
///   be read, a WAV piece is not integer PCM or holds no whole frame, WAV
///   pieces differ in sample rate, channels or sample size, the joined
///   samples do not fit the 32-bit lengths of a WAV file, or a frame or the
///   byte rate does not fit its field in a WAV header.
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

pub(super) fn invalid(message: &'static str) -> ProviderError {
    ProviderError::new(ErrorKind::InvalidResponse, message)
}

/// The fields any of `pieces` ignored, each once, in order.
fn ignored(pieces: &[Speech]) -> Vec<TtsField> {
    let fields: BTreeSet<TtsField> = pieces
        .iter()
        .flat_map(|piece| piece.ignored.iter().copied())
        .collect();
    fields.into_iter().collect()
}

/// The ids of the calls of every piece, in order.
fn provider_requests(pieces: &[Speech]) -> Vec<String> {
    pieces
        .iter()
        .flat_map(|piece| piece.provider_requests.iter().cloned())
        .collect()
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
        ignored: ignored(pieces),
        tokens: Tokens::total(pieces.iter().map(|piece| piece.tokens)),
        provider_requests: provider_requests(pieces),
    }
}

fn join_wav(pieces: &[Speech]) -> Result<Speech, ProviderError> {
    let mut read = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let wav = wav::read(&piece.audio).ok_or_else(|| invalid(UNREADABLE))?;
        if wav.layout.tag != PCM {
            return Err(invalid(NOT_PCM));
        }
        let runs = wav.sample_runs(&piece.audio);
        if runs.iter().all(|run| run.is_empty()) {
            return Err(invalid(NO_FRAMES));
        }
        read.push((piece, wav.layout, runs));
    }
    let layout = read
        .first()
        .map(|(_, layout, _)| *layout)
        .ok_or_else(|| invalid(NO_PIECES))?;
    if read.iter().any(|(_, other, _)| *other != layout) {
        return Err(invalid(DIFFERENT_LAYOUT));
    }
    let data_len = read
        .iter()
        .flat_map(|(_, _, runs)| runs)
        .try_fold(0usize, |sum, run| sum.checked_add(run.len()))
        .ok_or_else(|| invalid(TOO_LONG))?;
    let header = header(layout, data_len).map_err(invalid)?;
    let mut audio = BytesMut::with_capacity(WAV_HEADER + data_len + data_len % 2);
    audio.put_slice(&header);
    for (piece, _, runs) in &read {
        for run in runs {
            audio.put_slice(&piece.audio[run.clone()]);
        }
    }
    if data_len % 2 == 1 {
        audio.put_u8(0);
    }
    Ok(Speech {
        audio: Bytes::from(audio),
        format: AudioFormat::Wav,
        ignored: ignored(pieces),
        tokens: Tokens::total(pieces.iter().map(|piece| piece.tokens)),
        provider_requests: provider_requests(pieces),
    })
}

/// The 44-byte header of a WAV file of integer PCM in `layout` with
/// `data_len` bytes of samples, or the message to refuse it with: [`TOO_LONG`]
/// when a length does not fit its 32-bit field, [`TOO_WIDE`] when a frame
/// does not fit its 16-bit field or the byte rate its 32-bit field.
fn header(layout: Layout, data_len: usize) -> Result<Vec<u8>, &'static str> {
    let data = u32::try_from(data_len).map_err(|_| TOO_LONG)?;
    let riff = data
        .checked_add(data % 2)
        .and_then(|padded| padded.checked_add(RIFF_OVERHEAD))
        .ok_or(TOO_LONG)?;
    header_with(layout, riff, data)
}

/// The header of a WAV file whose length is not known yet: as [`header`]
/// writes it, with `0xFFFFFFFF` for both lengths. Decoders then play every
/// byte that follows.
pub(super) fn open_header(layout: Layout) -> Result<Vec<u8>, &'static str> {
    header_with(layout, u32::MAX, u32::MAX)
}

/// A header with `riff` and `data` as its lengths, or [`TOO_WIDE`].
fn header_with(layout: Layout, riff: u32, data: u32) -> Result<Vec<u8>, &'static str> {
    let frame = u16::try_from(layout.frame_bytes()).map_err(|_| TOO_WIDE)?;
    let byte_rate = layout
        .sample_rate
        .checked_mul(u32::from(frame))
        .ok_or(TOO_WIDE)?;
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
    Ok(header)
}

#[cfg(test)]
mod tests {
    //! The size limits of the header [`join`] writes, which a test of `join`
    //! itself could reach only with gigabytes of audio.

    use super::{Layout, PCM, TOO_LONG, TOO_WIDE, WAV_HEADER, header};

    const MONO_16: Layout = Layout {
        tag: PCM,
        channels: 1,
        sample_rate: 24_000,
        bits_per_sample: 16,
    };

    #[test]
    fn the_header_is_44_bytes_with_real_lengths() {
        let written = header(MONO_16, 10).unwrap_or_default();

        assert_eq!(written.len(), WAV_HEADER);
        assert_eq!(&written[4..8], &46u32.to_le_bytes());
        assert_eq!(&written[40..44], &10u32.to_le_bytes());
    }

    #[test]
    fn samples_that_do_not_fit_a_wav_length_are_refused() {
        let largest = usize::try_from(u32::MAX - 37).unwrap_or(0);

        assert!(header(MONO_16, largest).is_ok());
        for over in [largest + 1, largest + 2, largest + 37, largest + 38] {
            assert_eq!(header(MONO_16, over), Err(TOO_LONG), "{over}");
        }
    }

    #[test]
    fn a_byte_rate_that_does_not_fit_is_refused() {
        let fast = Layout {
            channels: 2,
            sample_rate: u32::MAX,
            ..MONO_16
        };

        assert_eq!(header(fast, 4), Err(TOO_WIDE));
    }

    #[test]
    fn a_frame_too_wide_for_its_field_is_refused_as_too_wide_not_too_long() {
        let wide = Layout {
            channels: u16::MAX,
            sample_rate: 1,
            ..MONO_16
        };

        assert_eq!(header(wide, 4), Err(TOO_WIDE));
        assert!(TOO_WIDE.contains("layout"));
    }
}
