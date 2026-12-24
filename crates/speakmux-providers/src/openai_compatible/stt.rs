//! Transcription through `POST <base URL>/audio/transcriptions`.

use async_trait::async_trait;
use reqwest::RequestBuilder;
use reqwest::multipart::{Form, Part};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use speakmux_core::speech::{
    ErrorKind, KeyCheck, LiveRequest, LiveSession, ProviderError, Segment, SttDetail, SttProvider,
    SttRequest, Tokens, Transcript, TranscriptStream, Word,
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

    fn hears_live(&self) -> bool {
        self.options.realtime
    }

    /// Opens a live session ([`session`](super::session)), when the vendor
    /// has them.
    async fn live(&self, request: LiveRequest) -> Result<LiveSession, ProviderError> {
        self.open_session(request).await
    }

    /// Transcribes one clip.
    ///
    /// The clip goes up as the form's `file`, named `audio.<extension>` with
    /// the format's media type, beside `model`, and `language` and `prompt`
    /// when set; a vendor whose options set
    /// [`language_as_list`](super::VendorOptions::language_as_list) gets the
    /// language as `languages[]` instead. `SttDetail::Text` asks for the
    /// `json` response format and the other two for `verbose_json`; a detail
    /// with words also asks for the `word` and `segment` timestamp
    /// granularities. The format has no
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
    /// An answer without `language` may name what it found as `languages`,
    /// `[{"code": ...}]`, as `gpt-transcribe` does; the first code is the
    /// transcript's language. An answer's `usage` gives the tokens billed,
    /// or the seconds billed when the answer has no `duration`. Neither is
    /// ever a reason to refuse an answer.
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
        let detail = request.detail;
        let post = self.post_clip(request, false)?;
        let answer = self.send(post).await?;
        transcript(&answer, detail)
    }

    /// Transcribes one clip, and gives the text as it is found from a vendor
    /// that does ([`stt_stream`](super::stt_stream)). A request for timings
    /// is answered whole: the events have no place for them.
    ///
    /// # Errors
    ///
    /// As [`transcribe`](SttProvider::transcribe).
    async fn transcribe_stream(
        &self,
        request: SttRequest,
    ) -> Result<TranscriptStream, ProviderError> {
        if !self.options.streams_text || request.detail != SttDetail::Text {
            return self.transcribe(request).await.map(TranscriptStream::from);
        }
        let post = self.post_clip(request, true)?;
        self.open_transcript(post).await
    }
}

impl OpenAiCompatible {
    /// The call that sends the clip of `request`; `stream` to get events.
    ///
    /// # Errors
    ///
    /// Returns an `UnsupportedCapability` error when the request needs
    /// something the vendor lacks.
    fn post_clip(
        &self,
        request: SttRequest,
        stream: bool,
    ) -> Result<RequestBuilder, ProviderError> {
        for capability in needed(&request) {
            self.options.require(capability)?;
        }
        let mut form = form(request, self.options.language_as_list)?;
        if stream {
            form = form.text("stream", "true");
        }
        let post = self.context.http.post(self.transcriptions.clone());
        Ok(post.multipart(form))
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

/// The multipart form for `request`. With `language_as_list` the language
/// goes in `languages[]`, a list of one, instead of `language`.
fn form(request: SttRequest, language_as_list: bool) -> Result<Form, ProviderError> {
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
        let field = if language_as_list {
            "languages[]"
        } else {
            "language"
        };
        form = form.text(field, language);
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
pub(super) fn transcript(answer: &Answer, detail: SttDetail) -> Result<Transcript, ProviderError> {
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
    let found = found_language(read("languages"));
    let duration: Option<Seconds> = part(read("duration"), detail, answer.status)?;
    let usage = Usage::read(read("usage"));
    let segments: Option<Vec<TimedText>> = part(read("segments"), detail, answer.status)?;
    let words: Option<Vec<TimedWord>> = part(read("words"), detail, answer.status)?;
    Ok(Transcript {
        provider_requests: Vec::new(),
        text,
        language: language.or(found),
        duration_seconds: duration.map(|Seconds(seconds)| seconds).or(usage.seconds),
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
        tokens: usage.tokens,
    })
}

/// The first language of a `languages` list, `[{"code": "fr"}]`, as
/// OpenAI's `gpt-transcribe` names the languages it found. `None` for an
/// empty list, a first entry without a code, or anything else: the list is
/// never needed for the transcript, so a list in another shape costs nothing.
fn found_language(value: Value) -> Option<String> {
    #[derive(Deserialize)]
    struct Found {
        code: String,
    }
    let found: Vec<Found> = serde_json::from_value(value).ok()?;
    found
        .into_iter()
        .next()
        .map(|first| first.code.trim().to_owned())
        .filter(|code| !code.is_empty())
}

/// What an answer's `usage` says was billed: the tokens counted, or the
/// seconds of audio.
#[derive(Default)]
struct Usage {
    tokens: Option<Tokens>,
    seconds: Option<f64>,
}

impl Usage {
    /// Reads `usage` in either shape of OpenAI's reference:
    /// `{"type": "tokens", "input_tokens", "output_tokens",
    /// "input_token_details": {"audio_tokens", "text_tokens"}}` or
    /// `{"type": "duration", "seconds"}`. Input tokens without details count
    /// as audio, the clip being what a transcription reads. Anything else,
    /// or nothing, is no usage: the transcript never depends on it.
    fn read(value: Value) -> Self {
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "lowercase")]
        enum Read {
            Tokens {
                input_tokens: u64,
                output_tokens: u64,
                #[serde(default)]
                input_token_details: Option<Details>,
            },
            Duration {
                seconds: Seconds,
            },
        }
        #[derive(Deserialize)]
        struct Details {
            #[serde(default)]
            audio_tokens: u64,
            #[serde(default)]
            text_tokens: u64,
        }
        match serde_json::from_value(value) {
            Ok(Read::Tokens {
                input_tokens,
                output_tokens,
                input_token_details,
            }) => {
                let (audio_in, text_in) = input_token_details
                    .map_or((input_tokens, 0), |details| {
                        (details.audio_tokens, details.text_tokens)
                    });
                Self {
                    tokens: Some(Tokens {
                        audio_in,
                        text_in,
                        audio_out: 0,
                        text_out: output_tokens,
                    }),
                    seconds: None,
                }
            }
            Ok(Read::Duration {
                seconds: Seconds(seconds),
            }) => Self {
                tokens: None,
                seconds: Some(seconds),
            },
            Err(_) => Self::default(),
        }
    }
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
