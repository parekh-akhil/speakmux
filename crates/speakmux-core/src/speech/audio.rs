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

    /// Every format that has a name, in the order of the declaration; `pcm`
    /// at the sample rate [`AudioFormat::from_name`] gives it.
    pub const ALL: [Self; 8] = [
        Self::Wav,
        Self::Mp3,
        Self::Flac,
        Self::Ogg,
        Self::Opus,
        Self::Webm,
        Self::M4a,
        Self::Pcm16 {
            sample_rate: Self::DEFAULT_PCM_SAMPLE_RATE,
        },
    ];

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
        Self::ALL
            .into_iter()
            .find(|format| format.extension() == name)
    }

    /// Every name a provider manifest may give this format in its
    /// `input_formats` and `output_formats` lists: the file extensions a
    /// file in this format is commonly given, in lower case.
    ///
    /// | Format | Names |
    /// | --- | --- |
    /// | `Wav` | `wav` |
    /// | `Mp3` | `mp3`, `mpeg`, `mpga` |
    /// | `M4a` | `m4a`, `mp4` |
    /// | `Flac` | `flac` |
    /// | `Ogg` | `ogg` |
    /// | `Opus` | `opus` |
    /// | `Webm` | `webm` |
    /// | `Pcm16` | `pcm` |
    ///
    /// This table is the one vocabulary of format names: the manifest
    /// checker refuses any other name, and the limits check compares a
    /// request's format with a manifest's list through it.
    #[must_use]
    pub fn manifest_names(self) -> &'static [&'static str] {
        match self {
            Self::Wav => &["wav"],
            Self::Mp3 => &["mp3", "mpeg", "mpga"],
            Self::M4a => &["m4a", "mp4"],
            Self::Flac => &["flac"],
            Self::Ogg => &["ogg"],
            Self::Opus => &["opus"],
            Self::Webm => &["webm"],
            Self::Pcm16 { .. } => &["pcm"],
        }
    }

    /// The format a manifest name or file extension stands for, by the table
    /// of [`AudioFormat::manifest_names`]: `mpga` and `mpeg` are MP3, `mp4`
    /// is MPEG-4 audio, `pcm` is 16-bit PCM at 24000 Hz. The name is
    /// compared exactly, so it must be in lower case.
    ///
    /// The same table names an uploaded file by its extension, so a clip
    /// sent as `.mpga`, `.mpeg` or `.mp4` gets the format a manifest means
    /// by those names. Any other name returns `None`.
    #[must_use]
    pub fn from_manifest_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|format| format.manifest_names().contains(&name))
    }

    /// Every media type audio in this format is commonly sent with: its own
    /// [`mime`](AudioFormat::mime) first, then the aliases clients and
    /// libraries use, in lower case.
    ///
    /// | Format | Media types |
    /// | --- | --- |
    /// | `Wav` | `audio/wav`, `audio/x-wav`, `audio/wave`, `audio/vnd.wave` |
    /// | `Mp3` | `audio/mpeg`, `audio/mp3` |
    /// | `M4a` | `audio/mp4`, `audio/x-m4a`, `audio/m4a` |
    /// | `Flac` | `audio/flac`, `audio/x-flac` |
    /// | `Ogg` | `audio/ogg` |
    /// | `Opus` | `audio/opus` |
    /// | `Webm` | `audio/webm` |
    /// | `Pcm16` | `audio/pcm` |
    #[must_use]
    pub fn media_types(self) -> &'static [&'static str] {
        match self {
            Self::Wav => &["audio/wav", "audio/x-wav", "audio/wave", "audio/vnd.wave"],
            Self::Mp3 => &["audio/mpeg", "audio/mp3"],
            Self::M4a => &["audio/mp4", "audio/x-m4a", "audio/m4a"],
            Self::Flac => &["audio/flac", "audio/x-flac"],
            Self::Ogg => &["audio/ogg"],
            Self::Opus => &["audio/opus"],
            Self::Webm => &["audio/webm"],
            Self::Pcm16 { .. } => &["audio/pcm"],
        }
    }

    /// The format a media type stands for, by the table of
    /// [`AudioFormat::media_types`], compared in any case. The media type
    /// is compared whole, so parameters (`; codecs=1`) must be taken off
    /// first. `audio/pcm` is 16-bit PCM at 24000 Hz. Any other media type
    /// returns `None`.
    #[must_use]
    pub fn from_media_type(media_type: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| {
            format
                .media_types()
                .iter()
                .any(|known| known.eq_ignore_ascii_case(media_type))
        })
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
