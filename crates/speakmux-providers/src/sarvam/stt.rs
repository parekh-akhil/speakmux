//! Transcription through `POST <base URL>/speech-to-text`: the form that
//! carries a clip and the options of a request, and the transcript of the
//! answer.
//!
//! The fields are those of
//! <https://docs.sarvam.ai/api-reference/speech-to-text/transcribe>, read on
//! 2026-12-31.

use std::time::Duration;

use async_trait::async_trait;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use speakmux_core::speech::{
    AudioFormat, ErrorKind, KeyCheck, ProviderError, Refusal, Segment, SttDetail, SttProvider,
    SttRequest, Transcript, Word, wav_duration,
};

use super::error::invalid_response;
use super::{Answer, Sarvam, answered_language, language_code};
use crate::key_terms;

/// The older speech-to-text model, which has no key terms and no word times.
pub(super) const SAARAS_3: &str = "saaras:v3";

/// The language code that asks Sarvam to find the language.
const FIND_THE_LANGUAGE: &str = "unknown";

/// The output Sarvam is asked for: the language that was spoken, with
/// punctuation, and numbers written as figures.
const MODE: &str = "transcribe";

#[async_trait]
impl SttProvider for Sarvam {
    /// Checks the key with a list that costs nothing
    /// ([`Sarvam::check_key`]).
    async fn check_key(&self) -> Option<Result<KeyCheck, ProviderError>> {
        Some(Sarvam::check_key(self).await)
    }

    /// Transcribes one clip.
    ///
    /// The form holds the clip as `file`, named `audio.<extension>` with its
    /// media type (Opus goes as Ogg, its container), then `model`,
    /// `mode=transcribe` and `language_code`, the language as Sarvam names it
    /// or `unknown`, with which Sarvam finds it. The key terms of the prompt
    /// go as `keyterms`, a JSON array in one field. A request for words adds
    /// `timestamp_granularity=word`, one for segments
    /// `timestamp_granularity=segment`.
    ///
    /// The text is the answer's `transcript`; the language is its
    /// `language_code`, else the one sent. A word Sarvam could not time comes
    /// without times and is left out of the words; the text has it. Sarvam
    /// gives no length of the clip, so for a request with timings that of a
    /// WAV clip is measured here. It gives no confidence in the words, only in
    /// the language, so none is returned.
    ///
    /// # Errors
    ///
    /// Each of these is returned before anything is sent: an
    /// `UnsupportedFormat` refusal for a clip of raw PCM; an
    /// `UnsupportedCapability` refusal for a request that asks for words and
    /// segments together, of which Sarvam gives one at a time, and, on
    /// `saaras:v3`, for words and for a prompt that has key terms. Returns
    /// `Auth` when the key is empty or cannot be sent as a header, `Timeout`
    /// or `Transport` when no answer arrives, and the error for the status
    /// when Sarvam rejects the request. Returns `InvalidResponse` when a
    /// successful answer is not JSON with a `transcript`, and when the timings
    /// that were asked for are missing or cannot be read.
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        let form = form(&request)?;
        let post = self.context.http.post(self.transcribe.clone());
        let answer = self.send(post.multipart(form)).await?;
        read(&answer, &request)
    }
}

/// The form for `request`, as [`Sarvam::transcribe`] says.
///
/// # Errors
///
/// The refusals of [`Sarvam::transcribe`].
fn form(request: &SttRequest) -> Result<Form, ProviderError> {
    let (extension, mime) = match request.audio.format {
        AudioFormat::Pcm16 { .. } => {
            return Err(refused(
                ErrorKind::UnsupportedFormat,
                "this provider is not sent clips of raw PCM; send WAV or another container",
            ));
        }
        AudioFormat::Opus => ("ogg", "audio/ogg"),
        other => (other.extension(), other.mime()),
    };
    let older = request.model == SAARAS_3;
    let granularity = match request.detail {
        SttDetail::Text => None,
        SttDetail::Segments => Some("segment"),
        SttDetail::Words if older => {
            return Err(refused(
                ErrorKind::UnsupportedCapability,
                "this model gives no word timings; use saaras:v4",
            ));
        }
        SttDetail::Words => Some("word"),
        SttDetail::WordsAndSegments => {
            return Err(refused(
                ErrorKind::UnsupportedCapability,
                "this provider gives words or segments, not both in one request",
            ));
        }
    };
    let terms: Vec<&str> = request
        .prompt
        .iter()
        .flat_map(|prompt| key_terms::of(prompt))
        .collect();
    if older && !terms.is_empty() {
        return Err(refused(
            ErrorKind::UnsupportedCapability,
            "this model takes no prompt; use saaras:v4 for key terms",
        ));
    }
    let length = request.audio.bytes.len() as u64;
    let clip = Part::stream_with_length(request.audio.bytes.clone(), length)
        .file_name(format!("audio.{extension}"))
        .mime_str(mime)
        .map_err(|_| {
            ProviderError::new(
                ErrorKind::InvalidRequest,
                "the clip's media type could not be set",
            )
        })?;
    let mut form = Form::new()
        .part("file", clip)
        .text("model", request.model.clone())
        .text("mode", MODE)
        .text(
            "language_code",
            sent_language(request).unwrap_or_else(|| FIND_THE_LANGUAGE.to_owned()),
        );
    if let Some(granularity) = granularity {
        form = form.text("timestamp_granularity", granularity);
    }
    if !terms.is_empty() {
        form = form.text("keyterms", serde_json::json!(terms).to_string());
    }
    Ok(form)
}

/// The language `request` names, as Sarvam names it; `None` when it names
/// none or an empty one.
fn sent_language(request: &SttRequest) -> Option<String> {
    request.language.as_deref().and_then(language_code)
}

/// A refusal before anything is sent.
fn refused(kind: ErrorKind, reason: &'static str) -> ProviderError {
    ProviderError::refused(kind, Refusal::Other(reason))
}

/// The answer of a transcription, with only the fields the adapter reads.
#[derive(Deserialize)]
struct Heard {
    transcript: String,
    #[serde(default)]
    language_code: Option<String>,
}

/// The timings of an answer: a list that is missing stays `None`.
#[derive(Deserialize)]
struct Timings {
    #[serde(default)]
    words: Option<Vec<TimedText>>,
    #[serde(default)]
    segments: Option<Vec<TimedText>>,
}

/// A word or a segment. A word that could not be timed has no times.
#[derive(Deserialize)]
struct TimedText {
    text: String,
    #[serde(default)]
    start: Option<f64>,
    #[serde(default)]
    end: Option<f64>,
}

/// The transcript of a successful answer to `request`.
///
/// # Errors
///
/// Returns `InvalidResponse`, with fixed text, when the answer is not JSON
/// with a string `transcript`, and when it lacks the timings `request` asked
/// for, or they cannot be read.
fn read(answer: &Answer, request: &SttRequest) -> Result<Transcript, ProviderError> {
    let heard: Heard = serde_json::from_slice(&answer.body).map_err(|_| {
        invalid_response(
            answer.status,
            "the provider's answer is not a transcript that can be read",
        )
    })?;
    let mut segments = Vec::new();
    let mut words = Vec::new();
    let mut duration_seconds = None;
    if request.detail != SttDetail::Text {
        let unreadable = || {
            invalid_response(
                answer.status,
                "the provider's answer has no timings that can be read",
            )
        };
        let timings: Timings = serde_json::from_slice(&answer.body).map_err(|_| unreadable())?;
        if request.detail.words() {
            words = timings
                .words
                .ok_or_else(unreadable)?
                .into_iter()
                .filter_map(|timed| {
                    Some(Word {
                        start: timed.start?,
                        end: timed.end?,
                        word: timed.text,
                    })
                })
                .collect();
        } else {
            segments = timings
                .segments
                .ok_or_else(unreadable)?
                .into_iter()
                .map(|timed| {
                    Ok(Segment {
                        start: timed.start.ok_or_else(unreadable)?,
                        end: timed.end.ok_or_else(unreadable)?,
                        text: timed.text,
                        ..Segment::default()
                    })
                })
                .collect::<Result<_, ProviderError>>()?;
        }
        duration_seconds = wav_duration(&request.audio.bytes)
            .as_ref()
            .map(Duration::as_secs_f64);
    }
    let language = heard
        .language_code
        .or_else(|| sent_language(request))
        .as_deref()
        .and_then(answered_language);
    Ok(Transcript {
        text: heard.transcript,
        language,
        duration_seconds,
        segments,
        words,
        confidence: None,
        tokens: None,
        provider_requests: Vec::new(),
    })
}
