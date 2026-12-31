//! The multipart form of a transcription request, read into an [`Upload`].

use std::fmt;

use axum::extract::Multipart;
use axum::extract::multipart::{Field, MultipartError, MultipartRejection};
use axum::http::StatusCode;
use bytes::Bytes;
use speakmux_core::speech::{AudioFormat, AudioInput, LengthOnly, SttDetail};

use crate::error::{ApiError, Code};
use crate::model::MODEL;

/// The part that holds a recording.
pub(crate) const FILE: &str = "file";
const LANGUAGE: &str = "language";
const PROMPT: &str = "prompt";
const RESPONSE_FORMAT: &str = "response_format";
const TEMPERATURE: &str = "temperature";
const STREAM: &str = "stream";
/// The name of the granularities field, as the OpenAI clients send it.
pub(super) const GRANULARITIES: &str = "timestamp_granularities[]";

const NOT_MULTIPART: &str = "the request body must be `multipart/form-data` with a boundary";
const UNREADABLE: &str = "the multipart form of the request could not be read";
const TOO_LARGE: &str = "the request body is larger than `max_request_bytes`";
const NO_FILE: &str = "the form has no `file` part";
const TWO_FILES: &str = "the form has more than one `file` part";
const EMPTY_FILE: &str = "the `file` part is empty";
const NO_MODEL: &str = "the form has no `model` field";
const TWICE: &str = "this field is in the form more than once";
const NOT_TEXT: &str = "this field is not text in UTF-8";
const RESPONSE_FORMATS: &str = "`response_format` must be `json`, `text` or `verbose_json`";
const GRANULARITY_VALUES: &str = "`timestamp_granularities[]` must be `word` or `segment`";
const GRANULARITY_FORMAT: &str =
    "`timestamp_granularities[]` needs `response_format` to be `verbose_json`";
const STREAM_VALUES: &str = "`stream` must be `true` or `false`";
const STREAM_FORMAT: &str = "`stream` gives events with the text alone, so it needs \
                             `response_format` to be `json` or `text`";
const NO_EVENTS: &str = "`stream` is not available: `[streaming]` is off on this gateway; leave \
                         the field out for the whole answer";
const UNKNOWN_FORMAT: &str = "the audio format could not be told from the `file` part's file \
                              name extension or its content type, or it is not one the \
                              gateway knows";

/// The shape of the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResponseFormat {
    /// `{"text": "..."}`.
    Json,
    /// The text alone, as `text/plain`.
    Text,
    /// The text with the language, the duration and timings.
    VerboseJson,
}

/// A transcription request as the form gives it, checked. Its `Debug` output
/// gives the lengths of the audio and of the prompt, not what they hold.
pub(super) struct Upload {
    pub(super) model: String,
    pub(super) audio: AudioInput,
    pub(super) language: Option<String>,
    pub(super) prompt: Option<String>,
    pub(super) format: ResponseFormat,
    /// Whether the answer lists segments: `verbose_json` with `segment` or
    /// no granularity asked for.
    pub(super) segments: bool,
    /// Whether the answer lists words: `word` was asked for.
    pub(super) words: bool,
    /// Whether the client wants the text sent on while it is found.
    pub(super) stream: bool,
}

impl fmt::Debug for Upload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Upload")
            .field("model", &self.model)
            .field("audio", &self.audio)
            .field("language", &self.language)
            .field("prompt", &self.prompt.as_deref().map(LengthOnly))
            .field("format", &self.format)
            .field("segments", &self.segments)
            .field("words", &self.words)
            .field("stream", &self.stream)
            .finish()
    }
}

impl Upload {
    /// The timing detail to ask the provider for.
    pub(super) fn detail(&self) -> SttDetail {
        if self.words && self.segments {
            SttDetail::WordsAndSegments
        } else if self.words {
            SttDetail::Words
        } else if self.format == ResponseFormat::VerboseJson {
            SttDetail::Segments
        } else {
            SttDetail::Text
        }
    }
}

/// The parts of the form, as they came.
#[derive(Default)]
struct Parts {
    file: Option<File>,
    model: Option<String>,
    language: Option<String>,
    prompt: Option<String>,
    response_format: Option<String>,
    granularities: Vec<String>,
    stream: Option<String>,
}

/// The `file` part.
pub(crate) struct File {
    name: Option<String>,
    content_type: Option<String>,
    bytes: Bytes,
}

/// Reads and checks the form of a transcription request. While `streaming`
/// is off, `stream` is refused.
///
/// # Errors
///
/// Returns `invalid_request`, naming the field when there is one, for a
/// body that is not a multipart form or cannot be read, a form without
/// exactly one non-empty `file` part or without `model`, a field written
/// twice or not in UTF-8, and a `response_format` or
/// `timestamp_granularities[]` the endpoint does not take; `input_too_large`
/// for a body over `max_request_bytes`; and `unsupported_format` naming
/// `file` when the audio format cannot be told.
pub(super) async fn read(
    multipart: Result<Multipart, MultipartRejection>,
    streaming: bool,
) -> Result<Upload, ApiError> {
    let parts = parts(self::multipart(multipart)?).await?;
    checked(parts, streaming)
}

/// The form of a request.
///
/// # Errors
///
/// Returns `invalid_request` for a body that is not a multipart form.
pub(crate) fn multipart(
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Multipart, ApiError> {
    multipart.map_err(|_| ApiError::new(Code::InvalidRequest, NOT_MULTIPART))
}

/// Every part of the form the endpoint reads. Any other part is skipped.
async fn parts(mut multipart: Multipart) -> Result<Parts, ApiError> {
    let mut parts = Parts::default();
    while let Some(field) = multipart.next_field().await.map_err(unreadable)? {
        let Some(name) = field.name().map(str::to_owned) else {
            continue;
        };
        match name.as_str() {
            FILE => parts.file = Some(file(field, parts.file.is_some()).await?),
            MODEL => once(&mut parts.model, field, MODEL).await?,
            LANGUAGE => once(&mut parts.language, field, LANGUAGE).await?,
            PROMPT => once(&mut parts.prompt, field, PROMPT).await?,
            RESPONSE_FORMAT => once(&mut parts.response_format, field, RESPONSE_FORMAT).await?,
            STREAM => once(&mut parts.stream, field, STREAM).await?,
            GRANULARITIES | "timestamp_granularities" => {
                parts.granularities.push(text(field, GRANULARITIES).await?);
            }
            // Read nowhere: the sampling temperature is the provider's own
            // business and is not passed on.
            TEMPERATURE => {}
            _ => {}
        }
    }
    Ok(parts)
}

/// The `file` part; `seen` says whether the form had one already, which
/// makes this one refused.
pub(crate) async fn file(field: Field<'_>, seen: bool) -> Result<File, ApiError> {
    if seen {
        return Err(ApiError::new(Code::InvalidRequest, TWO_FILES).with_param(FILE));
    }
    let name = field.file_name().map(str::to_owned);
    let content_type = field.content_type().map(str::to_owned);
    let bytes = field.bytes().await.map_err(unreadable)?;
    Ok(File {
        name,
        content_type,
        bytes,
    })
}

/// A text field that may be written once, into `slot`.
pub(crate) async fn once(
    slot: &mut Option<String>,
    field: Field<'_>,
    name: &'static str,
) -> Result<(), ApiError> {
    if slot.is_some() {
        return Err(ApiError::new(Code::InvalidRequest, TWICE).with_param(name));
    }
    *slot = Some(text(field, name).await?);
    Ok(())
}

/// The text of `field`, named `name` in an error.
async fn text(field: Field<'_>, name: &'static str) -> Result<String, ApiError> {
    let bytes = field.bytes().await.map_err(unreadable)?;
    String::from_utf8(bytes.to_vec())
        .map_err(|_| ApiError::new(Code::InvalidRequest, NOT_TEXT).with_param(name))
}

/// The error of a form that could not be read: `input_too_large` when the
/// body went over `max_request_bytes`, `invalid_request` otherwise.
pub(crate) fn unreadable(error: MultipartError) -> ApiError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ApiError::new(Code::InputTooLarge, TOO_LARGE)
    } else {
        ApiError::new(Code::InvalidRequest, UNREADABLE)
    }
}

/// The upload of `parts`, checked in the order of the fields.
fn checked(parts: Parts, streaming: bool) -> Result<Upload, ApiError> {
    let invalid = |message, param| ApiError::new(Code::InvalidRequest, message).with_param(param);
    let file = present(parts.file)?;
    let model = parts.model.ok_or_else(|| invalid(NO_MODEL, MODEL))?;
    let format = match parts.response_format.as_deref() {
        None | Some("json") => ResponseFormat::Json,
        Some("text") => ResponseFormat::Text,
        Some("verbose_json") => ResponseFormat::VerboseJson,
        Some(_) => return Err(invalid(RESPONSE_FORMATS, RESPONSE_FORMAT)),
    };
    let mut segments = format == ResponseFormat::VerboseJson && parts.granularities.is_empty();
    let mut words = false;
    for granularity in &parts.granularities {
        match granularity.as_str() {
            "segment" => segments = true,
            "word" => words = true,
            _ => return Err(invalid(GRANULARITY_VALUES, GRANULARITIES)),
        }
    }
    if !parts.granularities.is_empty() && format != ResponseFormat::VerboseJson {
        return Err(invalid(GRANULARITY_FORMAT, GRANULARITIES));
    }
    let stream = match parts.stream.as_deref() {
        None | Some("") => false,
        Some(value) if value.eq_ignore_ascii_case("false") => false,
        Some(value) if value.eq_ignore_ascii_case("true") => true,
        Some(_) => return Err(invalid(STREAM_VALUES, STREAM)),
    };
    if stream && !streaming {
        return Err(invalid(NO_EVENTS, STREAM));
    }
    if stream && format == ResponseFormat::VerboseJson {
        return Err(invalid(STREAM_FORMAT, STREAM));
    }
    Ok(Upload {
        model,
        audio: audio(Some(file))?,
        language: parts.language.filter(|language| !language.is_empty()),
        prompt: parts.prompt.filter(|prompt| !prompt.is_empty()),
        format,
        segments,
        words,
        stream,
    })
}

/// The `file` part, which must be there and not empty.
fn present(file: Option<File>) -> Result<File, ApiError> {
    let invalid = |message| ApiError::new(Code::InvalidRequest, message).with_param(FILE);
    let file = file.ok_or_else(|| invalid(NO_FILE))?;
    if file.bytes.is_empty() {
        return Err(invalid(EMPTY_FILE));
    }
    Ok(file)
}

/// The recording of the `file` part.
///
/// # Errors
///
/// Returns `invalid_request` without the part or with an empty one, and
/// `unsupported_format` when the audio format cannot be told.
pub(crate) fn audio(file: Option<File>) -> Result<AudioInput, ApiError> {
    let file = present(file)?;
    let format = audio_format(&file)
        .ok_or_else(|| ApiError::new(Code::UnsupportedFormat, UNKNOWN_FORMAT).with_param(FILE))?;
    Ok(AudioInput {
        bytes: file.bytes,
        format,
    })
}

/// The format of the file: by the extension of its file name, in any case,
/// through the names of [`AudioFormat::from_manifest_name`]; failing that,
/// by its content type without parameters, in any case, through the media
/// types and aliases of [`AudioFormat::from_media_type`].
fn audio_format(file: &File) -> Option<AudioFormat> {
    let by_name = file
        .name
        .as_deref()
        .and_then(|name| name.rsplit(['/', '\\']).next())
        .and_then(|name| name.rsplit_once('.'))
        .and_then(|(_, extension)| {
            AudioFormat::from_manifest_name(&extension.to_ascii_lowercase())
        });
    by_name.or_else(|| {
        let content_type = file.content_type.as_deref()?;
        AudioFormat::from_media_type(content_type.split(';').next()?.trim())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload(format: ResponseFormat, segments: bool, words: bool) -> Upload {
        Upload {
            model: "listen".to_owned(),
            audio: AudioInput {
                bytes: Bytes::from_static(b"zq-audio"),
                format: AudioFormat::Wav,
            },
            language: None,
            prompt: Some("zq-prompt".to_owned()),
            format,
            segments,
            words,
            stream: false,
        }
    }

    #[test]
    fn the_detail_says_whether_words_segments_or_both_were_asked_for() {
        let verbose = ResponseFormat::VerboseJson;
        let cases = [
            (upload(ResponseFormat::Json, false, false), SttDetail::Text),
            (upload(verbose, true, false), SttDetail::Segments),
            (upload(verbose, false, true), SttDetail::Words),
            (upload(verbose, true, true), SttDetail::WordsAndSegments),
        ];

        for (upload, detail) in cases {
            assert_eq!(upload.detail(), detail, "{upload:?}");
        }
    }

    #[test]
    fn debug_gives_the_length_of_the_users_content() {
        let upload = upload(ResponseFormat::Json, false, false);

        let debug = format!("{upload:?}");

        assert!(!debug.contains("zq"), "{debug}");
        assert!(debug.contains("prompt: Some(9 bytes)"), "{debug}");
    }
}
