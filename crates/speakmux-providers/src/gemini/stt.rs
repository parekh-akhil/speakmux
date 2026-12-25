//! Transcription through the Interactions endpoint: the JSON body of a
//! request, with the clip inline in base64.
//!
//! The fields are those of <https://ai.google.dev/gemini-api/docs/transcribe>
//! and <https://ai.google.dev/api/interactions-api>. The two differ on where
//! word timings are asked for: the guide puts `timestamp_granularities`
//! inside `mode`, the API reference beside it in `transcription_config`.
//! This adapter follows the guide. Moving the field from [`Mode`] to
//! [`TranscriptionConfig`] is the whole change if the live call shows the
//! reference's form to be the one that works.

use async_trait::async_trait;
use base64::display::Base64Display;
use base64::engine::general_purpose::STANDARD;
use serde::{Serialize, Serializer};
use speakmux_core::speech::{
    AudioFormat, ErrorKind, KeyCheck, LiveRequest, LiveSession, ProviderError, Refusal, SttDetail,
    SttProvider, SttRequest, Transcript,
};

use super::interaction::Way;
use super::{Gemini, interaction, transcript};
use crate::key_terms;

/// The most bytes that JSON can write for one byte of a string: a control
/// character becomes `\u00XX`.
const MOST_ESCAPED: usize = 6;

/// Room for the fixed parts of the body: its field names, the audio part's
/// type and media type, and the mode of word timings.
const FIXED_PARTS: usize = 512;

/// The JSON body of a transcription.
#[derive(Serialize)]
struct Body<'a> {
    model: &'a str,
    store: bool,
    input: [AudioPart<'a>; 1],
    #[serde(skip_serializing_if = "Option::is_none")]
    generation_config: Option<GenerationConfig<'a>>,
}

/// The clip, inline.
#[derive(Serialize)]
struct AudioPart<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    data: Base64<'a>,
    mime_type: &'static str,
}

/// Bytes written as a base64 string, straight into the JSON being written,
/// with no copy of the base64 kept anywhere else.
struct Base64<'a>(&'a [u8]);

impl Serialize for Base64<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&Base64Display::new(self.0, &STANDARD))
    }
}

#[derive(Serialize)]
struct GenerationConfig<'a> {
    transcription_config: TranscriptionConfig<'a>,
}

#[derive(Serialize)]
struct TranscriptionConfig<'a> {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    language_codes: Vec<&'a str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    custom_vocabulary: Vec<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<Mode>,
}

/// The mode that asks for the timing of each word, as the guide writes it.
#[derive(Serialize)]
struct Mode {
    #[serde(rename = "type")]
    kind: &'static str,
    timestamp_granularities: [&'static str; 1],
}

/// The mode of a request that asks for word timings.
const WORD_TIMINGS: Mode = Mode {
    kind: "verbatim",
    timestamp_granularities: ["word"],
};

#[async_trait]
impl SttProvider for Gemini {
    /// Checks the key with the list of models ([`Gemini::check_key`]).
    async fn check_key(&self) -> Option<Result<KeyCheck, ProviderError>> {
        Some(Gemini::check_key(self).await)
    }

    /// Transcribes one clip.
    ///
    /// The body is `{"model", "store": false, "input": [{"type": "audio",
    /// "data": <base64>, "mime_type"}], "generation_config":
    /// {"transcription_config": {...}}}`. `transcription_config` holds
    /// `language_codes`, the request's language unchanged, when it names one
    /// (an empty language names none, and Gemini then finds the language);
    /// `custom_vocabulary`, the key terms of the prompt (its parts between
    /// commas and line ends, trimmed, without the empty ones); and, when the
    /// request asks for words, `mode` with `timestamp_granularities:
    /// ["word"]`. `generation_config` is left out when it would be empty.
    ///
    /// The text is that of the answer's text parts, joined; the words are
    /// its `word_info` annotations, read only when the request asks for
    /// words. Gemini documents no detected language, no confidence and no
    /// duration: the language is the one sent, and the other two are none.
    /// The tokens are those of the answer's `usage`.
    ///
    /// # Errors
    ///
    /// Each of these is returned before anything is sent: an
    /// `UnsupportedCapability` refusal for a request that asks for segments,
    /// alone or beside words, which Gemini does not give, and for one that asks for words and has a
    /// prompt with key terms, which Gemini cannot combine; and an
    /// `UnsupportedFormat` refusal for a clip of raw PCM. Returns `Auth` when
    /// the key is empty or cannot be sent as a header, `Timeout` or
    /// `Transport` when no answer arrives, the error for the status when
    /// Google rejects the request, `Upstream` when the interaction did not
    /// complete, and `InvalidResponse` when a successful answer is not an
    /// interaction, has no text, or, for a request that asked for words, has
    /// a word timing that cannot be read.
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        let body = body_of(&request)?;
        let answer = self.send(body).await?;
        let read = interaction::outputs(answer.status, &answer.body, Way::Transcription)?;
        let (text, words) = transcript::read(answer.status, &read.parts, request.detail)?;
        Ok(Transcript {
            provider_requests: Vec::new(),
            text,
            language: language_of(&request).map(str::to_owned),
            duration_seconds: None,
            segments: Vec::new(),
            words,
            confidence: None,
            tokens: read.tokens,
        })
    }

    /// Opens a live session (`session.rs`).
    async fn live(&self, request: LiveRequest) -> Result<LiveSession, ProviderError> {
        self.open_session(request).await
    }

    fn hears_live(&self) -> bool {
        true
    }
}

/// The language `request` names: none when it is empty or blank.
fn language_of(request: &SttRequest) -> Option<&str> {
    request
        .language
        .as_deref()
        .filter(|language| !language.trim().is_empty())
}

/// The JSON body of a transcription of `request`, written into one buffer of
/// [`capacity_for`] bytes, so the clip's base64 is written once and the
/// buffer never grows.
///
/// # Errors
///
/// Returns the refusals of [`refuse_what_gemini_lacks`] and [`mime_type`],
/// and an `InvalidRequest` error when the body cannot be written. Every
/// field is a string, a list of strings, a boolean or base64, which JSON can
/// always write, so that error does not arise; it is returned because nothing
/// in this crate may panic.
pub(super) fn body_of(request: &SttRequest) -> Result<Vec<u8>, ProviderError> {
    let mime_type = mime_type(request.audio.format)?;
    let terms: Vec<&str> = request
        .prompt
        .as_deref()
        .into_iter()
        .flat_map(key_terms::of)
        .collect();
    refuse_what_gemini_lacks(request.detail, &terms)?;
    let config = TranscriptionConfig {
        language_codes: language_of(request).into_iter().collect(),
        custom_vocabulary: terms,
        mode: request.detail.words().then_some(WORD_TIMINGS),
    };
    let body = Body {
        model: &request.model,
        store: false,
        input: [AudioPart {
            kind: "audio",
            data: Base64(&request.audio.bytes),
            mime_type,
        }],
        generation_config: written(&config).then_some(GenerationConfig {
            transcription_config: config,
        }),
    };
    let mut json = Vec::with_capacity(capacity_for(request));
    serde_json::to_writer(&mut json, &body).map_err(|_| {
        ProviderError::new(
            ErrorKind::InvalidRequest,
            "the request to the provider could not be written",
        )
    })?;
    Ok(json)
}

/// Whether `config` has anything to write.
fn written(config: &TranscriptionConfig<'_>) -> bool {
    !config.language_codes.is_empty()
        || !config.custom_vocabulary.is_empty()
        || config.mode.is_some()
}

/// Refuses a request for what Gemini does not give or cannot combine.
///
/// # Errors
///
/// Returns an `UnsupportedCapability` refusal when `detail` asks for
/// segments, alone or beside words, and when it asks for words while the
/// prompt has `terms`.
fn refuse_what_gemini_lacks(detail: SttDetail, terms: &[&str]) -> Result<(), ProviderError> {
    let reason = match detail {
        SttDetail::Segments | SttDetail::WordsAndSegments => {
            "this provider gives word timings and no segments"
        }
        SttDetail::Words if !terms.is_empty() => {
            "this provider cannot combine a prompt with word timings; send one or the other"
        }
        SttDetail::Text | SttDetail::Words => return Ok(()),
    };
    Err(ProviderError::refused(
        ErrorKind::UnsupportedCapability,
        Refusal::Other(reason),
    ))
}

/// The media type Gemini is told for a clip in `format`, from the list of
/// the API reference.
///
/// # Errors
///
/// Returns an `UnsupportedFormat` refusal for raw PCM: Gemini would need its
/// rate and channels beside it, and no live call has checked them.
fn mime_type(format: AudioFormat) -> Result<&'static str, ProviderError> {
    Ok(match format {
        AudioFormat::Wav => "audio/wav",
        AudioFormat::Mp3 => "audio/mp3",
        AudioFormat::Flac => "audio/flac",
        AudioFormat::Ogg => "audio/ogg",
        AudioFormat::Opus => "audio/opus",
        AudioFormat::Webm => "audio/webm",
        AudioFormat::M4a => "audio/m4a",
        AudioFormat::Pcm16 { .. } => {
            return Err(ProviderError::refused(
                ErrorKind::UnsupportedFormat,
                Refusal::Other(
                    "this provider is not sent clips of raw PCM; send WAV or another container",
                ),
            ));
        }
    })
}

/// The most bytes the JSON body of `request` can take: the base64 of the
/// clip, every string of the request escaped at most, and the fixed parts.
pub(super) fn capacity_for(request: &SttRequest) -> usize {
    let clip = request.audio.bytes.len();
    let base64 = base64::encoded_len(clip, true).unwrap_or(clip);
    let strings = request.model.len()
        + request.language.as_deref().map_or(0, str::len)
        + request.prompt.as_deref().map_or(0, str::len);
    base64
        .saturating_add(strings.saturating_mul(MOST_ESCAPED))
        .saturating_add(FIXED_PARTS)
}
