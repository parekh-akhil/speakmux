//! What one vendor of the OpenAI audio format offers.

use std::collections::BTreeSet;

use speakmux_core::speech::{AudioFormat, ErrorKind, ProviderError, Voice};

/// Something a request can ask of the adapter that a vendor may not offer.
///
/// A vendor lists what it lacks in [`VendorOptions::unsupported`]. The
/// adapter then refuses a request that needs it with an
/// [`ErrorKind::UnsupportedCapability`] error, before anything is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Capability {
    /// Naming the spoken language of a clip (`stt.language_hint`).
    LanguageHint,
    /// A prompt that biases a transcription (`stt.prompt`).
    Prompt,
    /// Segment timings, from the `verbose_json` response (`stt.verbose`).
    /// Word timings come in the same response, so refusing this refuses
    /// [`Capability::WordTimestamps`] too.
    Segments,
    /// Word timings (`stt.word_timestamps`).
    WordTimestamps,
    /// A speaking rate for synthesis (`tts.speed`).
    Speed,
    /// A voice list (`tts.voices`).
    Voices,
    /// Synthesis to WAV (`tts.format_wav`).
    FormatWav,
    /// Synthesis to MP3 (`tts.format_mp3`).
    FormatMp3,
    /// Synthesis to FLAC.
    FormatFlac,
    /// Synthesis to Ogg.
    FormatOgg,
    /// Synthesis to Opus (`tts.format_opus`).
    FormatOpus,
    /// Synthesis to WebM.
    FormatWebm,
    /// Synthesis to MPEG-4 audio.
    FormatM4a,
    /// Synthesis to raw PCM, at any sample rate (`tts.format_pcm`).
    FormatPcm,
}

impl Capability {
    /// The capability a synthesis to `format` needs.
    pub(super) fn of_format(format: AudioFormat) -> Self {
        match format {
            AudioFormat::Wav => Self::FormatWav,
            AudioFormat::Mp3 => Self::FormatMp3,
            AudioFormat::Flac => Self::FormatFlac,
            AudioFormat::Ogg => Self::FormatOgg,
            AudioFormat::Opus => Self::FormatOpus,
            AudioFormat::Webm => Self::FormatWebm,
            AudioFormat::M4a => Self::FormatM4a,
            AudioFormat::Pcm16 { .. } => Self::FormatPcm,
        }
    }

    /// The capability as a refusal names it.
    fn described(self) -> &'static str {
        match self {
            Self::LanguageHint => "a language hint",
            Self::Prompt => "a prompt",
            Self::Segments => "segment timings",
            Self::WordTimestamps => "word timings",
            Self::Speed => "a speaking speed",
            Self::Voices => "a voice list",
            Self::FormatWav => "WAV output",
            Self::FormatMp3 => "MP3 output",
            Self::FormatFlac => "FLAC output",
            Self::FormatOgg => "Ogg output",
            Self::FormatOpus => "Opus output",
            Self::FormatWebm => "WebM output",
            Self::FormatM4a => "MPEG-4 audio output",
            Self::FormatPcm => "PCM output",
        }
    }
}

/// How one vendor differs from the full OpenAI audio format.
///
/// The default value supports everything and has no voices, which suits a
/// server about which nothing is known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VendorOptions {
    /// The voices [`TtsProvider::voices`](speakmux_core::speech::TtsProvider::voices)
    /// returns, for every model. The OpenAI format has no endpoint that lists
    /// voices, so the list is fixed here.
    pub voices: Vec<Voice>,
    /// What the vendor does not offer. A request that needs one of these is
    /// refused without being sent.
    pub unsupported: BTreeSet<Capability>,
}

impl VendorOptions {
    /// Checks that the vendor offers `capability`.
    ///
    /// # Errors
    ///
    /// Returns an [`ErrorKind::UnsupportedCapability`] error that names the
    /// capability when the vendor lists it as unsupported.
    pub(super) fn require(&self, capability: Capability) -> Result<(), ProviderError> {
        if self.unsupported.contains(&capability) {
            return Err(ProviderError::new(
                ErrorKind::UnsupportedCapability,
                format!("this provider does not support {}", capability.described()),
            ));
        }
        Ok(())
    }
}
