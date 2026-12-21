//! Transcription through `POST <base URL>/audio/transcriptions`.

use async_trait::async_trait;
use reqwest::multipart::{Form, Part};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use speakmux_core::speech::{
    ErrorKind, KeyCheck, ProviderError, Segment, SttDetail, SttProvider, SttRequest, Transcript,
    Word,
};

use super::error::invalid_response;
use super::{Answer, Capability, OpenAiCompatible};

/// A length of time in seconds, given as a JSON number or as a string that
/// holds a number, as some servers send it. It is finite and not negative.
#[derive(Deserialize)]
#[serde(try_from = "NumberOrText")]
struct Seconds(f64);

#[derive(Deserialize)]
#[serde(untagged)]
enum NumberOrText {
    Number(f64),
    Text(String),
}

impl TryFrom<NumberOrText> for Seconds {
    type Error = &'static str;

    fn try_from(given: NumberOrText) -> Result<Self, Self::Error> {
        let seconds = match given {
            NumberOrText::Number(seconds) => Some(seconds),
            NumberOrText::Text(text) => text.trim().parse().ok(),
        };
        seconds
            .filter(|seconds: &f64| seconds.is_finite() && *seconds >= 0.0)
            .map(Self)
            .ok_or("not a number of seconds")
    }
}

/// A segment of a `verbose_json` answer. The start, the end and the text
/// must be there; each other field is kept when the provider sent it in the
/// shape the OpenAI API gives it, and left out otherwise, so that a provider
/// that fills one of them its own way does not cost the segment.
#[derive(Deserialize)]
struct TimedText {
    start: f64,
    end: f64,
    text: String,
    #[serde(default, deserialize_with = "if_readable")]
    seek: Option<u64>,
    #[serde(default, deserialize_with = "if_readable")]
    tokens: Option<Vec<u64>>,
    #[serde(default, deserialize_with = "if_readable")]
    temperature: Option<f64>,
    #[serde(default, deserialize_with = "if_readable")]
    avg_logprob: Option<f64>,
    #[serde(default, deserialize_with = "if_readable")]
    compression_ratio: Option<f64>,
    #[serde(default, deserialize_with = "if_readable")]
    no_speech_prob: Option<f64>,
}

impl From<TimedText> for Segment {
    fn from(timed: TimedText) -> Self {
        Self {
            start: timed.start,
            end: timed.end,
            text: timed.text,
            seek: timed.seek,
            tokens: timed.tokens,
            temperature: timed.temperature,
            avg_logprob: timed.avg_logprob,
            compression_ratio: timed.compression_ratio,
            no_speech_prob: timed.no_speech_prob,
        }
    }
}

/// Reads a field as `T`, or as `None` when it is `null` or in another shape.
fn if_readable<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[derive(Deserialize)]
struct TimedWord {
    start: f64,
    end: f64,
    word: String,
}

#[async_trait]
impl SttProvider for OpenAiCompatible {
    /// Checks the key with the list of models ([`OpenAiCompatible::check_key`]).
    async fn check_key(&self) -> Option<Result<KeyCheck, ProviderError>> {
        Some(OpenAiCompatible::check_key(self).await)
    }

    /// Transcribes one clip.
    ///
    /// The clip goes up as the form's `file`, named `audio.<extension>` with
    /// the format's media type, beside `model`, and `language` and `prompt`
    /// when set. `SttDetail::Text` asks for the `json` response format and
    /// the other two for `verbose_json`; a detail with words also asks for
    /// the `word` and `segment` timestamp granularities. The format has no
    /// confidence score, so `confidence` is always `None`. A segment keeps
    /// the Whisper fields the provider sent (`seek`, `tokens`, `temperature`,
    /// `avg_logprob`, `compression_ratio`, `no_speech_prob`); one that is
    /// missing, `null` or in another shape is `None`.
    ///
    /// The answer's `duration` may be a number or a string that holds one. A
    /// duration that is negative or not finite counts as unreadable.
    /// With `SttDetail::Text` only the text matters: a language, a duration,
    /// a segment list or a word list that cannot be read is left out, and the
    /// transcript is returned without it.
    ///
    /// # Errors
    ///
    /// Returns an `UnsupportedCapability` error, before anything is sent,
    /// when the request needs something the vendor options list as
    /// unsupported. Returns `Auth` when the credential is empty or cannot be
    /// sent as a header, `Timeout` or `Transport` when no answer arrives, and the error
    /// for the status when the provider rejects the request. Returns
    /// `InvalidResponse` when a successful answer is not a JSON object with a
    /// string `text` field, and, when the request asked for segments or words, when the
    /// answer's language, duration, segments or words cannot be read.
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        for capability in needed(&request) {
            self.options.require(capability)?;
        }
        let detail = request.detail;
        let form = form(request)?;
        let post = self.context.http.post(self.transcriptions.clone());
        let answer = self.send(post.multipart(form)).await?;
        transcript(&answer, detail)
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
        SttDetail::Words | SttDetail::WordsAndSegments => {
            needed.extend([Capability::Segments, Capability::WordTimestamps]);
        }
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
        SttDetail::Segments | SttDetail::Words | SttDetail::WordsAndSegments => "verbose_json",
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
    if request.detail.words() {
        form = form
            .text("timestamp_granularities[]", "word")
            .text("timestamp_granularities[]", "segment");
    }
    Ok(form)
}

/// Reads a successful answer to a request that asked for `detail`.
///
/// The answer of the `json` and `verbose_json` response formats is a JSON
/// object. Only its `text` is always there. The other parts are read one by
/// one with [`part`], so that one of them in an unexpected shape does not
/// have to cost the transcript. Anything that is not an object, a list that
/// happens to start with a string for example, is not a transcript.
fn transcript(answer: &Answer, detail: SttDetail) -> Result<Transcript, ProviderError> {
    let not_a_transcript = || {
        invalid_response(
            answer.status,
            "the provider's transcription answer is not a JSON object with a `text` field",
        )
    };
    let mut fields: Map<String, Value> =
        serde_json::from_slice(&answer.body).map_err(|_| not_a_transcript())?;
    let Some(Value::String(text)) = fields.remove("text") else {
        return Err(not_a_transcript());
    };
    let mut read = |name: &str| fields.remove(name).unwrap_or_default();
    let language: Option<String> = part(read("language"), detail, answer.status)?;
    let duration: Option<Seconds> = part(read("duration"), detail, answer.status)?;
    let segments: Option<Vec<TimedText>> = part(read("segments"), detail, answer.status)?;
    let words: Option<Vec<TimedWord>> = part(read("words"), detail, answer.status)?;
    Ok(Transcript {
        provider_requests: Vec::new(),
        text,
        language,
        duration_seconds: duration.map(|Seconds(seconds)| seconds),
        segments: segments
            .unwrap_or_default()
            .into_iter()
            .map(Segment::from)
            .collect(),
        words: words
            .unwrap_or_default()
            .into_iter()
            .map(|timed| Word {
                start: timed.start,
                end: timed.end,
                word: timed.word,
            })
            .collect(),
        confidence: None,
        tokens: None,
    })
}

/// Reads one optional part of an answer. A missing or `null` part is `None`.
///
/// A part that cannot be read is also `None` when the request asked for the
/// text only, so a server that fills a field the caller did not ask for in
/// its own way does not lose the caller the transcript. A list is read whole
/// or not at all.
///
/// # Errors
///
/// Returns an `InvalidResponse` error when the part cannot be read and the
/// request asked for segments or words: the caller then relies on what the
/// answer says beyond its text.
fn part<T: DeserializeOwned>(
    value: Value,
    detail: SttDetail,
    status: u16,
) -> Result<Option<T>, ProviderError> {
    match serde_json::from_value(value) {
        Ok(read) => Ok(read),
        Err(_) if detail == SttDetail::Text => Ok(None),
        Err(_) => Err(invalid_response(
            status,
            "the provider's transcription answer holds a language, a duration or timings \
             that cannot be read",
        )),
    }
}
