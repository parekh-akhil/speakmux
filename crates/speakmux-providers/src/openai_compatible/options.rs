//! What one vendor of the OpenAI audio format offers.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use speakmux_core::speech::{AudioFormat, ErrorKind, ProviderError, Refusal, Voice};

/// The PCM sample rate OpenAI returns, and so the one a vendor is taken to
/// return until its options say otherwise.
const DEFAULT_PCM_SAMPLE_RATE: u32 = 24_000;

/// The speed that asks for nothing: the pace a vendor speaks at when a
/// request sets no speed.
const NORMAL_SPEED: f32 = 1.0;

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
    /// A speaking rate for synthesis (`tts.speed`). A vendor that lists it
    /// is still sent a request with a speed of exactly 1.0, without the
    /// `speed` field: 1.0 asks for nothing the vendor has to offer. Any
    /// other speed is refused.
    Speed,
    /// A voice list (`tts.voices`).
    Voices,
    /// Instructions on how to speak (`instructions` of a speech request).
    /// Unlike the others, a vendor that lists it does not refuse a request
    /// that sets instructions: they are not sent, and the speech says so
    /// ([`Speech::ignored`](speakmux_core::speech::Speech::ignored)), so
    /// that a client written for OpenAI still gets speech.
    Instructions,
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
    /// Synthesis to raw PCM (`tts.format_pcm`). A vendor that offers it
    /// returns one sample rate, [`VendorOptions::pcm_sample_rate`].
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

    /// What a refusal of a request that needs the capability says.
    fn lacking(self) -> &'static str {
        match self {
            Self::LanguageHint => "this provider does not support a language hint",
            Self::Prompt => "this provider does not support a prompt",
            Self::Segments => "this provider does not support segment timings",
            Self::WordTimestamps => "this provider does not support word timings",
            Self::Speed => "this provider does not support a speaking speed other than 1.0",
            Self::Voices => "this provider does not support a voice list",
            Self::Instructions => "this provider does not support instructions on how to speak",
            Self::FormatWav => "this provider does not support WAV output",
            Self::FormatMp3 => "this provider does not support MP3 output",
            Self::FormatFlac => "this provider does not support FLAC output",
            Self::FormatOgg => "this provider does not support Ogg output",
            Self::FormatOpus => "this provider does not support Opus output",
            Self::FormatWebm => "this provider does not support WebM output",
            Self::FormatM4a => "this provider does not support MPEG-4 audio output",
            Self::FormatPcm => "this provider does not support PCM output",
        }
    }
}

/// How one vendor differs from the full OpenAI audio format.
///
/// The default value supports everything, has no voices for any model,
/// returns PCM at 24000 Hz and takes the language hint as the single field
/// `language`, which suits a server about which nothing is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorOptions {
    /// The voices of each model, keyed by the model's identifier as a request
    /// names it.
    /// [`TtsProvider::voices`](speakmux_core::speech::TtsProvider::voices)
    /// returns the list of the model it is asked about. A model that is not a
    /// key here has no known voices, and the list returned for it is empty.
    /// The OpenAI format has no endpoint that lists voices, so the lists are
    /// fixed here.
    pub voices: BTreeMap<String, Vec<Voice>>,
    /// What the vendor does not offer, or accepts and ignores. A request
    /// that needs one of these is refused without being sent, except for
    /// [`Capability::Instructions`], which is left out of the request.
    pub unsupported: BTreeSet<Capability>,
    /// The sample rate, in samples per second, of the PCM audio the vendor
    /// returns. The OpenAI format has no field that asks for a rate, so a
    /// request for [`AudioFormat::Pcm16`] at any other rate is refused with
    /// an [`ErrorKind::UnsupportedFormat`] error, before anything is sent,
    /// and the audio that comes back is labelled with this rate. The default
    /// is 24000, which is what OpenAI returns.
    pub pcm_sample_rate: u32,
    /// Whether the vendor takes the language hint as a list, the form field
    /// `languages[]`, in place of the single field `language`. OpenAI's
    /// `gpt-transcribe` takes the list and asks that the two fields are not
    /// sent together; most other servers know only `language`. The default
    /// is `false`.
    pub language_as_list: bool,
    /// Whether the vendor transcribes speech while it is spoken, in the
    /// transcription sessions of OpenAI's Realtime API at `<base
    /// URL>/realtime`. The default is `false`.
    pub realtime: bool,
    /// The longest the vendor lets such a session go on. The default is
    /// `None`: it does not say.
    pub live_lasts: Option<Duration>,
    /// Whether the vendor gives the text of a clip while it finds it, as
    /// server-sent events, when the form has `stream` set. The default is
    /// `false`: the text then comes at once, when it is complete.
    pub streams_text: bool,
}

impl Default for VendorOptions {
    fn default() -> Self {
        Self {
            voices: BTreeMap::new(),
            unsupported: BTreeSet::new(),
            pcm_sample_rate: DEFAULT_PCM_SAMPLE_RATE,
            language_as_list: false,
            realtime: false,
            live_lasts: None,
            streams_text: false,
        }
    }
}

impl VendorOptions {
    /// Checks that the vendor can return audio in `format`, and gives the
    /// format the returned audio is in.
    ///
    /// # Errors
    ///
    /// Returns an [`ErrorKind::UnsupportedCapability`] error when the vendor
    /// lists the format as unsupported, and an
    /// [`ErrorKind::UnsupportedFormat`] error that names the supported rate
    /// when `format` is PCM at another sample rate than the vendor returns.
    pub(super) fn output(&self, format: AudioFormat) -> Result<AudioFormat, ProviderError> {
        self.require(Capability::of_format(format))?;
        match format {
            AudioFormat::Pcm16 { sample_rate } if sample_rate != self.pcm_sample_rate => {
                Err(ProviderError::new(
                    ErrorKind::UnsupportedFormat,
                    format!(
                        "this provider returns PCM at {} Hz only, not at {sample_rate} Hz",
                        self.pcm_sample_rate
                    ),
                ))
            }
            _ => Ok(format),
        }
    }

    /// Gives the speed to send for the speed a request sets, if any.
    ///
    /// A vendor that supports a speed is sent the request's speed as it is,
    /// 1.0 included. A vendor that lists [`Capability::Speed`] as unsupported
    /// is sent no speed: a request without one, or with a speed of 1.0, goes
    /// out without the field, because 1.0 asks for the pace the vendor
    /// speaks at anyway.
    ///
    /// The comparison with 1.0 is exact. 1.0 is represented exactly as an
    /// `f32`, so a caller that writes 1.0 gets it, and a value that is only
    /// near 1.0, such as 1.001, still asks for another pace and is refused.
    /// A speed that is not a number is refused as well.
    ///
    /// # Errors
    ///
    /// Returns an [`ErrorKind::UnsupportedCapability`] error when the vendor
    /// lists a speed as unsupported and `requested` is any speed other than
    /// 1.0.
    pub(super) fn speed(&self, requested: Option<f32>) -> Result<Option<f32>, ProviderError> {
        match requested {
            Some(speed)
                if speed == NORMAL_SPEED && self.unsupported.contains(&Capability::Speed) =>
            {
                Ok(None)
            }
            Some(_) => {
                self.require(Capability::Speed)?;
                Ok(requested)
            }
            None => Ok(None),
        }
    }

    /// Whether the vendor offers `capability`.
    pub(super) fn supports(&self, capability: Capability) -> bool {
        !self.unsupported.contains(&capability)
    }

    /// Checks that the vendor offers `capability`.
    ///
    /// # Errors
    ///
    /// Returns an [`ErrorKind::UnsupportedCapability`] error that names the
    /// capability when the vendor lists it as unsupported.
    pub(super) fn require(&self, capability: Capability) -> Result<(), ProviderError> {
        if !self.supports(capability) {
            return Err(ProviderError::refused(
                ErrorKind::UnsupportedCapability,
                Refusal::Other(capability.lacking()),
            ));
        }
        Ok(())
    }
}
