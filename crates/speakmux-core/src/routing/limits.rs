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
//! The language of a request is checked against the `languages` of the model
//! too, while `[language]` has `enforce` on, and refused with
//! `UnsupportedLanguage`: see [`check_stt`] and [`check_tts`].
//!
//! [`spoken`] is the one rule of whether a target speaks a text whole or in
//! pieces: the check of the limits and the engine both ask it.
//!
//! # Format names
//!
//! A manifest names formats by file extension. An [`AudioFormat`] matches a
//! list that holds any of its names, by the one table of
//! [`AudioFormat::manifest_names`]; the manifest checker refuses a name
//! outside it.

use std::num::NonZeroUsize;
use std::time::Duration;

use crate::config::{ChunkingConfig, LanguageConfig, same_language};
use crate::manifest::{Model, Status};
use crate::speech::{
    AudioFormat, ErrorKind, LiveRequest, ProviderError, Refusal, SttRequest, TtsRequest, Voice,
    can_join, split, wav_duration,
};

/// The limits of one model, as its manifest writes them.
///
/// A field the manifest leaves out is no limit: `None` for a number, an
/// empty list for the formats and the languages. A model whose kind's
/// manifest lists no models of its own (an `openai_compatible` server) has
/// no limits at all, [`Limits::default`].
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
    /// The languages the model speaks, as the manifest lists them. An empty
    /// list is no list: the language of a request is not checked against it.
    pub languages: Vec<String>,
    /// Whether the model takes no clips: a speech-to-text model for live
    /// transcription only, whose manifest marks `sync` unsupported.
    pub no_clips: bool,
    /// Whether the model has no live transcription: its manifest marks
    /// `live` unsupported.
    pub no_live: bool,
}

impl From<&Model> for Limits {
    fn from(model: &Model) -> Self {
        Self {
            max_bytes: model.max_bytes,
            max_chars: model.max_chars,
            max_clip_seconds: model.max_clip_seconds,
            input_formats: model.input_formats.clone(),
            output_formats: model.output_formats.clone(),
            languages: model.languages.clone(),
            no_clips: lacks(model, "sync"),
            no_live: lacks(model, "live"),
        }
    }
}

/// Whether the manifest marks `capability` unsupported for `model` itself.
fn lacks(model: &Model, capability: &str) -> bool {
    model
        .capabilities
        .get(capability)
        .is_some_and(|own| own.status == Status::Unsupported)
}

const NO_CLIPS: &str = "this model transcribes live audio only, not a clip";
const NO_LIVE: &str = "this model transcribes clips only, not speech while it is spoken";
const INPUT_FORMAT: &str = "the audio format is not one of this target's `input_formats`";
const TOO_MANY_BYTES: &str = "the audio is larger than this target's `max_bytes`";
const TOO_LONG_CLIP: &str = "the clip is longer than this target's `max_clip_seconds`";
const UNREADABLE_CLIP: &str = "the clip length could not be read from its WAV header, so this \
                               target's `max_clip_seconds` cannot be checked";
const OUTPUT_FORMAT: &str = "the speech format is not one of this target's `output_formats`";
const TOO_LONG_TEXT: &str = "the text is longer than this target's `max_chars` and chunking is off";
const NOT_SPOKEN: &str = "the language of the request is not one of this target's `languages`";
const NO_TEXT: &str = "the text to speak is empty";
const NOT_JOINABLE: &str = "the text is longer than this target's `max_chars`, and speech in \
                            this format cannot be joined from pieces";
const TOO_MANY_PIECES: &str = "the text would need more pieces at this target's `max_chars` than \
                               `max_pieces` of `[chunking]` allows";

/// Checks a speech-to-text request against `limits`, in this order: whether
/// the model takes clips at all, the language of the request against
/// `languages`, the audio format against `input_formats`, the length of the
/// audio in bytes against `max_bytes`, and the length of the clip against
/// `max_clip_seconds`.
///
/// The language is checked when `language.enforce` is on, the request has a
/// `language` that is not empty and `languages` is not empty: it passes when
/// it is the same language as one listed ([`same_language`]: the first parts
/// are equal, in either direction, without regard to case).
///
/// The length of a clip is read only for WAV, from its header
/// ([`wav_duration`]); a clip of another format is not decoded and its
/// length is not checked. A clip exactly at a limit is accepted.
///
/// # Errors
///
/// Returns an `UnsupportedCapability` error for a model without clips, and an
/// `UnsupportedLanguage` error when the language is checked and not listed;
/// its message is fixed and repeats nothing of the request. Then an
/// `UnsupportedFormat` error when the format is not in a non-empty `input_formats`, or when `max_clip_seconds` is set and the
/// clip is WAV whose length cannot be read; and an `InputTooLarge` error
/// when the audio is over `max_bytes` or the clip over `max_clip_seconds`.
pub fn check_stt(
    limits: &Limits,
    request: &SttRequest,
    language: &LanguageConfig,
) -> Result<(), ProviderError> {
    if limits.no_clips {
        return Err(refusal(ErrorKind::UnsupportedCapability, NO_CLIPS));
    }
    check_language(limits, request.language.as_deref(), language)?;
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

/// Checks a request for a live session against `limits`: whether the model
/// has live transcription at all, and its language, as [`check_stt`] checks
/// it. A manifest's other limits are those of clips.
///
/// # Errors
///
/// Returns an `UnsupportedCapability` error for a model without live
/// transcription, and an `UnsupportedLanguage` error when the language is
/// checked and not listed.
pub fn check_live(
    limits: &Limits,
    request: &LiveRequest,
    language: &LanguageConfig,
) -> Result<(), ProviderError> {
    if limits.no_live {
        return Err(refusal(ErrorKind::UnsupportedCapability, NO_LIVE));
    }
    check_language(limits, request.language.as_deref(), language)
}

/// Checks a text-to-speech request against `limits` and the target's
/// `voices`, in this order: that there is text to speak at all, the speech
/// format against `output_formats`, the language of the request against
/// `languages`, the `voice` against `voices`, and the length of the text in
/// characters against `max_chars`, as [`spoken`] judges it with `chunking`,
/// the settings of `[chunking]`. The language is checked as [`check_stt`]
/// checks it, with the settings of `[language]`, `language`.
///
/// `voice` is the voice the target is to speak in, which need not be the
/// one `request` names: the request may name an alias. `None` means that
/// there is none for this target, which is refused even when the target
/// lists no voices. `voices` is the list of voices the target offers; `None`
/// or an empty list means the target lists none and a voice is not checked.
/// Text exactly at the limit is accepted.
///
/// Gives back `voice`, the voice to ask the target for.
///
/// # Errors
///
/// Returns an `InvalidRequest` error when the text is empty or only
/// whitespace, which no target can speak, so the chain stops there; an
/// `UnsupportedFormat` error when the format is not in a non-empty
/// `output_formats`, an `UnsupportedLanguage` error when the language is
/// checked and not listed, an `UnsupportedCapability` error when there
/// is no `voice` or it is not in a non-empty `voices`, and the error of
/// [`spoken`] when the text is over `max_chars` and cannot be spoken in
/// pieces.
pub fn check_tts<'v>(
    limits: &Limits,
    request: &TtsRequest,
    voice: Option<&'v str>,
    voices: Option<&[Voice]>,
    chunking: &ChunkingConfig,
    language: &LanguageConfig,
) -> Result<&'v str, ProviderError> {
    if request.input.trim().is_empty() {
        return Err(refusal(ErrorKind::InvalidRequest, NO_TEXT));
    }
    if !listed(&limits.output_formats, request.format) {
        return Err(refusal(ErrorKind::UnsupportedFormat, OUTPUT_FORMAT));
    }
    check_language(limits, request.language.as_deref(), language)?;
    let offered = voices.unwrap_or_default();
    let voice = voice
        .filter(|voice| offered.is_empty() || offered.iter().any(|listed| listed.id == *voice))
        .ok_or_else(|| {
            ProviderError::refused(ErrorKind::UnsupportedCapability, Refusal::UnknownVoice)
        })?;
    spoken(limits, request, chunking).map(|_| voice)
}

/// How a target with `limits` speaks the text of `request`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spoken<'t> {
    /// In one call: the text is within `max_chars`, or the target has none.
    Whole,
    /// In one call per piece, in this order: the text split at `max_chars`
    /// ([`split`]), each piece borrowed from the request's text.
    InPieces(Vec<&'t str>),
}

/// Whether a target with `limits` speaks the text of `request` whole or in
/// pieces, under `chunking`, the settings of `[chunking]`.
///
/// Text within `max_chars`, counted in characters, is spoken whole. Longer
/// text is spoken in pieces when chunking is on, speech in the requested
/// format can be joined ([`can_join`]) and [`split`] gives at most
/// `max_pieces` pieces. Text that needs more pieces than that at its
/// fewest is refused without being split, so the work for a text far too
/// long for a target does not grow with the text: a piece drops only the
/// whitespace it is cut at, so `max_pieces` pieces hold at most
/// `max_pieces × max_chars` characters other than whitespace.
///
/// # Errors
///
/// Returns an `InputTooLarge` error when the text is over `max_chars` and
/// chunking is off, the format cannot be joined, or the text needs more
/// than `max_pieces` pieces; also when `max_chars` is 0, which leaves no
/// room for any piece.
pub fn spoken<'t>(
    limits: &Limits,
    request: &'t TtsRequest,
    chunking: &ChunkingConfig,
) -> Result<Spoken<'t>, ProviderError> {
    let Some(max) = limits.max_chars else {
        return Ok(Spoken::Whole);
    };
    let max = usize::try_from(max).unwrap_or(usize::MAX);
    let text = request.input.as_str();
    if text.chars().nth(max).is_none() {
        return Ok(Spoken::Whole);
    }
    if !chunking.enabled {
        return Err(refusal(ErrorKind::InputTooLarge, TOO_LONG_TEXT));
    }
    if !can_join(request.format) {
        return Err(refusal(ErrorKind::InputTooLarge, NOT_JOINABLE));
    }
    let most = usize::try_from(chunking.max_pieces).unwrap_or(usize::MAX);
    let too_many = || refusal(ErrorKind::InputTooLarge, TOO_MANY_PIECES);
    let Some(max) = NonZeroUsize::new(max) else {
        return Err(too_many());
    };
    let held = most.saturating_mul(max.get());
    if text
        .chars()
        .filter(|c| !c.is_whitespace())
        .nth(held)
        .is_some()
    {
        return Err(too_many());
    }
    let pieces = split(text, max);
    if pieces.len() > most {
        return Err(too_many());
    }
    Ok(Spoken::InPieces(pieces))
}

/// Refuses a request whose `asked` language the model does not list, when
/// `config` enforces. An empty language is none, as everywhere else.
fn check_language(
    limits: &Limits,
    asked: Option<&str>,
    config: &LanguageConfig,
) -> Result<(), ProviderError> {
    let Some(asked) = asked.filter(|asked| config.enforce && !asked.is_empty()) else {
        return Ok(());
    };
    let listed = &limits.languages;
    if listed.is_empty() || listed.iter().any(|code| same_language(asked, code)) {
        return Ok(());
    }
    Err(refusal(ErrorKind::UnsupportedLanguage, NOT_SPOKEN))
}

/// Whether `format` is in `names`; an empty list holds every format.
fn listed(names: &[String], format: AudioFormat) -> bool {
    names.is_empty()
        || format
            .manifest_names()
            .iter()
            .any(|name| names.iter().any(|listed| listed == name))
}

fn refusal(kind: ErrorKind, message: &'static str) -> ProviderError {
    ProviderError::refused(kind, Refusal::Other(message))
}
