//! Transcription through `POST <base URL>/stt/v3`: the form that carries a
//! clip and the options of a request, and the transcript of the answer.
//!
//! The fields are those of <https://docs.gnani.ai/api/STT/speech-to-text>,
//! read on 2026-12-21.

use async_trait::async_trait;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use speakmux_core::speech::{
    AudioFormat, ErrorKind, KeyCheck, LiveRequest, LiveSession, ProviderError, Refusal, SttDetail,
    SttProvider, SttRequest, Transcript,
};

use super::error::invalid_response;
use super::{Answer, Gnani, language_code};
use crate::key_terms;

/// The older speech-to-text model: it takes one language and no key terms,
/// and is what Gnani uses when no model is named.
pub(super) const PRISMA_2_5: &str = "prisma-v2.5";

/// The language code that asks `prisma-v3.0` to find the language.
pub(super) const FIND_THE_LANGUAGE: &str = "indic-auto";

/// The output Gnani is asked for: numbers, dates, times and money written
/// as figures, as Deepgram's `smart_format` gives them.
pub(super) const FORMAT: &str = "transcribe";

#[async_trait]
impl SttProvider for Gnani {
    /// Checks the key with a transcription that has no clip
    /// ([`Gnani::check_key`]).
    async fn check_key(&self) -> Option<Result<KeyCheck, ProviderError>> {
        Some(Gnani::check_key(self).await)
    }

    /// Transcribes one clip.
    ///
    /// The form holds the clip as `audio_file`, named `audio.<extension>`
    /// with its media type (Opus goes as Ogg, its container), then
    /// `language_code`, `format=transcribe`, and, for any model but
    /// `prisma-v2.5`, `model` and the key terms of the prompt as `keyterms`,
    /// joined by commas. A language is written as Gnani names it
    /// (a bare code gets the region `IN`); with none, `prisma-v3.0` is sent `indic-auto`
    /// and finds the language. `prisma-v2.5` is the model Gnani uses when the
    /// form names none, so its form names none.
    ///
    /// The text is the answer's `transcript`; the language is its
    /// `detected_language_code`, else the one sent. Gnani returns no
    /// timings, duration or confidence. A clip of silence gives empty text,
    /// which is a success.
    ///
    /// # Errors
    ///
    /// Each of these is returned before anything is sent: an
    /// `UnsupportedFormat` refusal for a clip of raw PCM or WebM, which Gnani
    /// does not take; an `UnsupportedCapability` refusal for a request that
    /// asks for segments or words, which Gnani does not give, and, on
    /// `prisma-v2.5`, for a request with no language or with a prompt that
    /// has key terms. Returns `Auth` when the key is empty or cannot be sent
    /// as a header, `Timeout` or `Transport` when no answer arrives, and the
    /// error for the status when Gnani rejects the request. Returns
    /// `Upstream` when a successful answer says it did not succeed or that
    /// the transcript was cut short, and `InvalidResponse` when it is not
    /// JSON with a `transcript`.
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        let form = form(&request)?;
        let post = self.context.http.post(self.transcribe.clone());
        let answer = self.send(post.multipart(form)).await?;
        read(&answer, sent_language(&request))
    }

    /// Opens a live session (`session.rs`).
    async fn live(&self, request: LiveRequest) -> Result<LiveSession, ProviderError> {
        self.open_session(request).await
    }

    fn hears_live(&self) -> bool {
        true
    }
}

/// The language `request` names, as Gnani names it; `None` when it names
/// none or an empty one.
fn sent_language(request: &SttRequest) -> Option<String> {
    request.language.as_deref().and_then(language_code)
}

/// The form for `request`, as [`Gnani::transcribe`] says.
///
/// # Errors
///
/// The refusals of [`Gnani::transcribe`].
fn form(request: &SttRequest) -> Result<Form, ProviderError> {
    let (extension, mime) = match request.audio.format {
        AudioFormat::Pcm16 { .. } => {
            return Err(refused(
                ErrorKind::UnsupportedFormat,
                "this provider is not sent clips of raw PCM; send WAV or another container",
            ));
        }
        AudioFormat::Webm => {
            return Err(refused(
                ErrorKind::UnsupportedFormat,
                "this provider does not take WebM clips; send WAV, MP3, FLAC, Ogg or M4A",
            ));
        }
        AudioFormat::Opus => ("ogg", "audio/ogg"),
        other => (other.extension(), other.mime()),
    };
    if request.detail != SttDetail::Text {
        return Err(refused(
            ErrorKind::UnsupportedCapability,
            "this provider returns text only, without segments or word timings",
        ));
    }
    let Settings { language, terms } = settings(
        &request.model,
        request.language.as_deref(),
        request.prompt.as_deref(),
    )?;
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
        .part("audio_file", clip)
        .text(
            "language_code",
            language.unwrap_or_else(|| FIND_THE_LANGUAGE.to_owned()),
        )
        .text("format", FORMAT);
    if request.model != PRISMA_2_5 {
        form = form.text("model", request.model.clone());
        if !terms.is_empty() {
            form = form.text("keyterms", terms.join(","));
        }
    }
    Ok(form)
}

/// What a transcription, of a clip or live, is asked for.
pub(super) struct Settings<'r> {
    /// The language as Gnani names it, when the request names one.
    pub(super) language: Option<String>,
    /// The key terms of the prompt.
    pub(super) terms: Vec<&'r str>,
}

/// The settings for `model` of a request with this `language` and `prompt`.
///
/// # Errors
///
/// Refuses, on `prisma-v2.5`, a request with no language or with key terms.
pub(super) fn settings<'r>(
    model: &str,
    language: Option<&str>,
    prompt: Option<&'r str>,
) -> Result<Settings<'r>, ProviderError> {
    let language = language.and_then(language_code);
    let terms: Vec<&str> = prompt.into_iter().flat_map(key_terms::of).collect();
    if model == PRISMA_2_5 && language.is_none() {
        return Err(refused(
            ErrorKind::UnsupportedCapability,
            "this model needs a language; send one, or use prisma-v3.0, which finds it",
        ));
    }
    if model == PRISMA_2_5 && !terms.is_empty() {
        return Err(refused(
            ErrorKind::UnsupportedCapability,
            "this model takes no prompt; use prisma-v3.0 for key terms",
        ));
    }
    Ok(Settings { language, terms })
}

/// A refusal before anything is sent.
fn refused(kind: ErrorKind, reason: &'static str) -> ProviderError {
    ProviderError::refused(kind, Refusal::Other(reason))
}

/// The answer of a transcription, with only the fields the adapter reads.
#[derive(Deserialize)]
struct Heard {
    #[serde(default)]
    success: Option<bool>,
    #[serde(default)]
    transcript: Option<String>,
    #[serde(default)]
    detected_language_code: Option<String>,
    #[serde(default)]
    truncated: Option<bool>,
}

/// The transcript of a successful answer; `sent` is the language the request
/// named, as Gnani names it.
///
/// # Errors
///
/// Returns `Upstream` when the answer says `"success": false` or
/// `"truncated": true`, and `InvalidResponse`, with fixed text, when it is
/// not JSON with a string `transcript`.
fn read(answer: &Answer, sent: Option<String>) -> Result<Transcript, ProviderError> {
    let unreadable = || {
        invalid_response(
            answer.status,
            "the provider's answer is not a transcript that can be read",
        )
    };
    let heard: Heard = serde_json::from_slice(&answer.body).map_err(|_| unreadable())?;
    if heard.success == Some(false) {
        return Err(ProviderError::new(
            ErrorKind::Upstream,
            "the provider said the transcription did not succeed",
        )
        .with_status(answer.status));
    }
    if heard.truncated == Some(true) {
        return Err(ProviderError::new(
            ErrorKind::Upstream,
            "the provider cut the transcript short",
        )
        .with_status(answer.status));
    }
    let text = heard.transcript.ok_or_else(unreadable)?;
    let language = heard
        .detected_language_code
        .filter(|code| !code.trim().is_empty())
        .or(sent);
    Ok(Transcript {
        provider_requests: Vec::new(),
        text,
        language,
        duration_seconds: None,
        segments: Vec::new(),
        words: Vec::new(),
        confidence: None,
        tokens: None,
    })
}
