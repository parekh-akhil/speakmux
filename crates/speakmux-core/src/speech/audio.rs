use std::fmt;

use bytes::Bytes;

/// An audio container or codec a provider can accept or produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    /// RIFF WAVE.
    Wav,
    /// MPEG audio layer III.
    Mp3,
    /// Free Lossless Audio Codec.
    Flac,
    /// Ogg container, usually Vorbis.
    Ogg,
    /// Opus audio.
    Opus,
    /// WebM container.
    Webm,
    /// MPEG-4 audio.
    M4a,
    /// Raw signed 16-bit little-endian mono PCM with no header.
    Pcm16 {
        /// Samples per second.
        sample_rate: u32,
    },
}

impl AudioFormat {
    /// The sample rate [`AudioFormat::from_name`] assigns to `pcm`.
    const DEFAULT_PCM_SAMPLE_RATE: u32 = 24_000;

    /// The MIME type sent with, or expected from, audio in this format.
    pub fn mime(&self) -> &'static str {
        match self {
            Self::Wav => "audio/wav",
            Self::Mp3 => "audio/mpeg",
            Self::Flac => "audio/flac",
            Self::Ogg => "audio/ogg",
            Self::Opus => "audio/opus",
            Self::Webm => "audio/webm",
            Self::M4a => "audio/mp4",
            Self::Pcm16 { .. } => "audio/pcm",
        }
    }

    /// The lower-case file extension, without a dot. It is also the name
    /// [`AudioFormat::from_name`] accepts.
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
            Self::Opus => "opus",
            Self::Webm => "webm",
            Self::M4a => "m4a",
            Self::Pcm16 { .. } => "pcm",
        }
    }

    /// Parses a lower-case extension such as `wav` or `mp3`. `pcm` means 16-bit
    /// PCM at 24000 Hz. Any other name, including a differently cased one,
    /// returns `None`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "wav" => Some(Self::Wav),
            "mp3" => Some(Self::Mp3),
            "flac" => Some(Self::Flac),
            "ogg" => Some(Self::Ogg),
            "opus" => Some(Self::Opus),
            "webm" => Some(Self::Webm),
            "m4a" => Some(Self::M4a),
            "pcm" => Some(Self::Pcm16 {
                sample_rate: Self::DEFAULT_PCM_SAMPLE_RATE,
            }),
            _ => None,
        }
    }
}

/// Audio handed to a speech-to-text provider. Its `Debug` output gives the
/// length of the audio, not the audio.
#[derive(Clone, PartialEq, Eq)]
pub struct AudioInput {
    /// The encoded audio.
    pub bytes: Bytes,
    /// How `bytes` is encoded.
    pub format: AudioFormat,
}

impl fmt::Debug for AudioInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioInput")
            .field("bytes", &format_args!("{} bytes", self.bytes.len()))
            .field("format", &self.format)
            .finish()
    }
}
