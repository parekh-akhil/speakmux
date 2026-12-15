//! What one model of a provider accepts, from its kind's manifest, and the
//! check of a request against it before the model is called.
//!
//! The manifest is the one place a limit is written; [`Limits`] carries the
//! fields of one manifest model. [`check_stt`] and [`check_tts`] refuse a
//! request that is over one of them with a [`ProviderError`] of kind
//! `InputTooLarge`, `UnsupportedFormat` or `UnsupportedCapability`, and a
//! text-to-speech request without text with `InvalidRequest`, so the
//! fallback rule treats the refusal as it treats the same error from the
//! provider. A refusal message is fixed text that names the limit and
//! repeats nothing of the request.
//!
//! # Format names
//!
//! A manifest names formats by file extension. An [`AudioFormat`] matches a
//! list that holds any of its names:
//!
//! | Format | Names |
//! | --- | --- |
//! | `Wav` | `wav` |
//! | `Mp3` | `mp3`, `mpeg`, `mpga` |
//! | `M4a` | `m4a`, `mp4` |
//! | `Flac` | `flac` |
//! | `Ogg` | `ogg` |
//! | `Opus` | `opus` |
//! | `Webm` | `webm` |
//! | `Pcm16` | `pcm` |
//!
//! Names are compared exactly, as the manifest checker writes them: in
//! lower case.

use std::time::Duration;

use crate::manifest::Model;
use crate::speech::{
    AudioFormat, ErrorKind, ProviderError, SttRequest, TtsRequest, Voice, can_join, wav_duration,
};

/// The limits of one model, as its manifest writes them.
///
/// A field the manifest leaves out is no limit: `None` for a number, an
/// empty list for the formats. A model whose kind's manifest lists no models
/// of its own (an `openai_compatible` server) has no limits at all,
/// [`Limits::default`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Limits {
    /// The largest request body accepted, in bytes.
    pub max_bytes: Option<u64>,
    /// The longest text accepted, in characters.
    pub max_chars: Option<u32>,
    /// The longest audio clip accepted, in seconds.
    pub max_clip_seconds: Option<u32>,
    /// The audio formats accepted as input, by the names the manifest uses.
    pub input_formats: Vec<String>,
    /// The audio formats produced, by the names the manifest uses.
    pub output_formats: Vec<String>,
}

impl From<&Model> for Limits {
    fn from(model: &Model) -> Self {
        Self {
            max_bytes: model.max_bytes,
            max_chars: model.max_chars,
            max_clip_seconds: model.max_clip_seconds,
            input_formats: model.input_formats.clone(),
            output_formats: model.output_formats.clone(),
        }
    }
}

const INPUT_FORMAT: &str = "the audio format is not one of this target's `input_formats`";
const TOO_MANY_BYTES: &str = "the audio is larger than this target's `max_bytes`";
const TOO_LONG_CLIP: &str = "the clip is longer than this target's `max_clip_seconds`";
const UNREADABLE_CLIP: &str = "the clip length could not be read from its WAV header, so this \
                               target's `max_clip_seconds` cannot be checked";
const OUTPUT_FORMAT: &str = "the speech format is not one of this target's `output_formats`";
const UNKNOWN_VOICE: &str = "the voice is not one this target offers";
const TOO_LONG_TEXT: &str = "the text is longer than this target's `max_chars` and chunking is off";
const NO_TEXT: &str = "the text to speak is empty";
const NOT_JOINABLE: &str = "the text is longer than this target's `max_chars`, and speech in \
                            this format cannot be joined from pieces";

/// Checks a speech-to-text request against `limits`, in this order: the
/// audio format against `input_formats`, the length of the audio in bytes
/// against `max_bytes`, and the length of the clip against
/// `max_clip_seconds`.
///
/// The length of a clip is read only for WAV, from its header
/// ([`wav_duration`]); a clip of another format is not decoded and its
/// length is not checked. A clip exactly at a limit is accepted.
///
/// # Errors
///
/// Returns an `UnsupportedFormat` error when the format is not in a
/// non-empty `input_formats`, or when `max_clip_seconds` is set and the
/// clip is WAV whose length cannot be read; and an `InputTooLarge` error
/// when the audio is over `max_bytes` or the clip over `max_clip_seconds`.
pub fn check_stt(limits: &Limits, request: &SttRequest) -> Result<(), ProviderError> {
    let audio = &request.audio;
    if !listed(&limits.input_formats, audio.format) {
        return Err(refusal(ErrorKind::UnsupportedFormat, INPUT_FORMAT));
    }
    let bytes = u64::try_from(audio.bytes.len()).unwrap_or(u64::MAX);
    if limits.max_bytes.is_some_and(|max| bytes > max) {
        return Err(refusal(ErrorKind::InputTooLarge, TOO_MANY_BYTES));
    }
    match (limits.max_clip_seconds, audio.format) {
        (Some(max), AudioFormat::Wav) => match wav_duration(&audio.bytes) {
            None => Err(refusal(ErrorKind::UnsupportedFormat, UNREADABLE_CLIP)),
            Some(length) if length > Duration::from_secs(u64::from(max)) => {
                Err(refusal(ErrorKind::InputTooLarge, TOO_LONG_CLIP))
            }
            Some(_) => Ok(()),
        },
        _ => Ok(()),
    }
}

/// Checks a text-to-speech request against `limits` and the target's
/// `voices`, in this order: that there is text to speak at all, the speech
/// format against `output_formats`,
/// the voice against `voices`, and the length of the text in characters
/// against `max_chars`.
///
/// `voices` is the list of voices the target offers; `None` or an empty
/// list means the target lists none and the voice is not checked.
/// `chunking` is the switch of `[chunking]`: with it on, text over
/// `max_chars` is passed on to be spoken in pieces when speech in the
/// requested format can be joined ([`can_join`]). Text exactly at the limit
/// is accepted.
///
/// # Errors
///
/// Returns an `InvalidRequest` error when the text is empty or only
/// whitespace, which no target can speak, so the chain stops there; an
/// `UnsupportedFormat` error when the format is not in a
/// non-empty `output_formats`, an `UnsupportedCapability` error when the
/// voice is not in a non-empty `voices`, and an `InputTooLarge` error when
/// the text is over `max_chars` and chunking is off or the format cannot be
/// joined.
pub fn check_tts(
    limits: &Limits,
    request: &TtsRequest,
    voices: Option<&[Voice]>,
    chunking: bool,
) -> Result<(), ProviderError> {
    if request.input.trim().is_empty() {
        return Err(refusal(ErrorKind::InvalidRequest, NO_TEXT));
    }
    if !listed(&limits.output_formats, request.format) {
        return Err(refusal(ErrorKind::UnsupportedFormat, OUTPUT_FORMAT));
    }
    let offered = voices.unwrap_or_default();
    if !offered.is_empty() && !offered.iter().any(|voice| voice.id == request.voice) {
        return Err(refusal(ErrorKind::UnsupportedCapability, UNKNOWN_VOICE));
    }
    let over = limits.max_chars.is_some_and(|max| {
        let max = usize::try_from(max).unwrap_or(usize::MAX);
        request.input.chars().nth(max).is_some()
    });
    match (over, chunking, can_join(request.format)) {
        (false, _, _) | (true, true, true) => Ok(()),
        (true, false, _) => Err(refusal(ErrorKind::InputTooLarge, TOO_LONG_TEXT)),
        (true, true, false) => Err(refusal(ErrorKind::InputTooLarge, NOT_JOINABLE)),
    }
}

/// Whether `format` is in `names`; an empty list holds every format.
fn listed(names: &[String], format: AudioFormat) -> bool {
    names.is_empty()
        || format_names(format)
            .iter()
            .any(|name| names.iter().any(|listed| listed == name))
}

/// The names a manifest may give `format`: the table of the module.
fn format_names(format: AudioFormat) -> &'static [&'static str] {
    match format {
        AudioFormat::Wav => &["wav"],
        AudioFormat::Mp3 => &["mp3", "mpeg", "mpga"],
        AudioFormat::M4a => &["m4a", "mp4"],
        AudioFormat::Flac => &["flac"],
        AudioFormat::Ogg => &["ogg"],
        AudioFormat::Opus => &["opus"],
        AudioFormat::Webm => &["webm"],
        AudioFormat::Pcm16 { .. } => &["pcm"],
    }
}

fn refusal(kind: ErrorKind, message: &'static str) -> ProviderError {
    ProviderError::new(kind, message)
}
