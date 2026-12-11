//! Transcription through `POST <base URL>/audio/transcriptions`.

use async_trait::async_trait;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use speakmux_core::speech::{
    ErrorKind, ProviderError, Segment, SttDetail, SttProvider, SttRequest, Transcript, Word,
};

use super::error::invalid_response;
use super::{Answer, Capability, OpenAiCompatible};

/// The answer in the `json` and `verbose_json` response formats. Only `text`
/// is always there.
#[derive(Deserialize)]
struct Transcription {
    text: String,
    language: Option<String>,
    duration: Option<f64>,
    segments: Option<Vec<TimedText>>,
    words: Option<Vec<TimedWord>>,
}

#[derive(Deserialize)]
struct TimedText {
    start: f64,
    end: f64,
    text: String,
}

#[derive(Deserialize)]
struct TimedWord {
    start: f64,
    end: f64,
    word: String,
}

#[async_trait]
impl SttProvider for OpenAiCompatible {
    /// Transcribes one clip.
    ///
    /// The clip goes up as the form's `file`, named `audio.<extension>` with
    /// the format's media type, beside `model`, and `language` and `prompt`
    /// when set. `SttDetail::Text` asks for the `json` response format and
    /// the other two for `verbose_json`; `SttDetail::Words` also asks for the
    /// `word` and `segment` timestamp granularities. The format has no
    /// confidence score, so `confidence` is always `None`.
    ///
    /// # Errors
    ///
    /// Returns an `UnsupportedCapability` error, before anything is sent,
    /// when the request needs something the vendor options list as
    /// unsupported. Returns `Timeout` or `Transport` when no answer arrives,
    /// the error for the status when the provider rejects the request, and
    /// `InvalidResponse` when a successful answer is not JSON with a `text`
    /// field.
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        for capability in needed(&request) {
            self.options.require(capability)?;
        }
        let form = form(request)?;
        let post = self.context.http.post(self.transcriptions.clone());
        let answer = self.send(post.multipart(form)).await?;
        transcript(&answer)
    }
}

/// What `request` asks for beyond a plain transcription.
fn needed(request: &SttRequest) -> Vec<Capability> {
    let mut needed = Vec::new();
    if request.language.is_some() {
        needed.push(Capability::LanguageHint);
    }
    if request.prompt.is_some() {
        needed.push(Capability::Prompt);
    }
    match request.detail {
        SttDetail::Text => {}
        SttDetail::Segments => needed.push(Capability::Segments),
        SttDetail::Words => needed.extend([Capability::Segments, Capability::WordTimestamps]),
    }
    needed
}

/// The multipart form for `request`.
fn form(request: SttRequest) -> Result<Form, ProviderError> {
    let format = request.audio.format;
    let length = request.audio.bytes.len() as u64;
    let file = Part::stream_with_length(request.audio.bytes, length)
        .file_name(format!("audio.{}", format.extension()))
        .mime_str(format.mime())
        .map_err(|_| {
            ProviderError::new(
                ErrorKind::InvalidRequest,
                "the clip's media type could not be set",
            )
        })?;
    let response_format = match request.detail {
        SttDetail::Text => "json",
        SttDetail::Segments | SttDetail::Words => "verbose_json",
    };
    let mut form = Form::new()
        .part("file", file)
        .text("model", request.model)
        .text("response_format", response_format);
    if let Some(language) = request.language {
        form = form.text("language", language);
    }
    if let Some(prompt) = request.prompt {
        form = form.text("prompt", prompt);
    }
    if request.detail == SttDetail::Words {
        form = form
            .text("timestamp_granularities[]", "word")
            .text("timestamp_granularities[]", "segment");
    }
    Ok(form)
}

/// Reads a successful answer.
fn transcript(answer: &Answer) -> Result<Transcript, ProviderError> {
    let parsed: Transcription = serde_json::from_slice(&answer.body).map_err(|_| {
        invalid_response(
            answer.status,
            "the provider's transcription answer is not JSON with a `text` field",
        )
    })?;
    let segments = parsed.segments.unwrap_or_default();
    let words = parsed.words.unwrap_or_default();
    Ok(Transcript {
        text: parsed.text,
        language: parsed.language,
        duration_seconds: parsed.duration,
        segments: segments
            .into_iter()
            .map(|timed| Segment {
                start: timed.start,
                end: timed.end,
                text: timed.text,
            })
            .collect(),
        words: words
            .into_iter()
            .map(|timed| Word {
                start: timed.start,
                end: timed.end,
                word: timed.word,
            })
            .collect(),
        confidence: None,
    })
}
