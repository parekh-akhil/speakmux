//! Reads an interaction, the answer of the Interactions endpoint, for both
//! sides.
//!
//! The answer is described at <https://ai.google.dev/api/interactions-api>,
//! <https://ai.google.dev/gemini-api/docs/transcribe> and
//! <https://ai.google.dev/gemini-api/docs/speech-generation>:
//!
//! ```json
//! {"id": "interactions/...", "status": "completed",
//!  "steps": [{"id": "...", "type": "model_output",
//!             "content": [{"type": "text", "text": "...", "annotations": [...]},
//!                         {"type": "audio", "data": "<base64>", "mime_type": "audio/wav"}]}]}
//! ```
//!
//! What the model produced is the content of the steps of the type
//! `model_output`. The answer's `usage` gives the tokens Google counted,
//! read into [`Tokens`] for a price per token. Strings are borrowed from the answer where they hold no
//! JSON escape, so the base64 of a speech answer is not copied before it is
//! decoded. An optional string is read through [`Borrowed`]: serde borrows a
//! bare `Cow<str>` marked `borrow`, but copies one inside an `Option`.

use std::borrow::Cow;

use serde::Deserialize;
use serde_json::Value;
use speakmux_core::speech::{ErrorKind, ProviderError, Tokens};

use super::error::invalid_response;

/// The status of an interaction that has its whole answer.
pub(super) const COMPLETED: &str = "completed";

/// The type of a step that holds what the model produced.
const MODEL_OUTPUT: &str = "model_output";

/// A string of the answer, borrowed from it when it holds no JSON escape
/// and copied when it does.
///
/// serde borrows a `Cow<str>` only when it is the field's whole type, not
/// inside an `Option`; this wrapper is that whole type, so an
/// `Option<Borrowed>` borrows too.
#[derive(Deserialize)]
pub(super) struct Borrowed<'a>(#[serde(borrow)] pub(super) Cow<'a, str>);

impl Borrowed<'_> {
    /// The string.
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

/// An interaction, with only the fields the adapter reads.
#[derive(Deserialize)]
struct Interaction<'a> {
    #[serde(borrow, default)]
    status: Option<Borrowed<'a>>,
    #[serde(borrow, default)]
    steps: Option<Vec<Step<'a>>>,
    #[serde(default)]
    usage: Option<Usage>,
}

/// The `usage` of an interaction: the tokens Google counted, in all and by
/// modality. Recorded answers of 2026-12-20 give `input_tokens_by_modality`
/// on both sides and `output_tokens_by_modality` for speech only.
#[derive(Deserialize)]
pub(super) struct Usage {
    #[serde(default)]
    total_input_tokens: Option<u64>,
    #[serde(default)]
    total_output_tokens: Option<u64>,
    #[serde(default)]
    total_thought_tokens: Option<u64>,
    #[serde(default)]
    input_tokens_by_modality: Option<Vec<ByModality>>,
    #[serde(default)]
    output_tokens_by_modality: Option<Vec<ByModality>>,
}

/// The tokens of one modality.
#[derive(Deserialize)]
struct ByModality {
    #[serde(default)]
    modality: Option<String>,
    #[serde(default)]
    tokens: Option<u64>,
}

/// Which way a request goes: what it reads and writes when Google does not
/// say by modality.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// A transcription: reads audio, writes text.
    Transcription,
    /// A synthesis: reads text, writes audio.
    Speech,
}

impl Usage {
    /// The tokens counted, as [`Tokens`]: each direction from its list by
    /// modality when there is one, `audio` and `text` apart, and otherwise
    /// its total as the modality `way` reads or writes. Thought tokens are
    /// written text, as Google bills them.
    pub(super) fn tokens(&self, way: Way) -> Tokens {
        let (read_audio, wrote_audio) = match way {
            Way::Transcription => (true, false),
            Way::Speech => (false, true),
        };
        let (audio_in, text_in) = split(
            self.input_tokens_by_modality.as_deref(),
            self.total_input_tokens,
            read_audio,
        );
        let (audio_out, text_out) = split(
            self.output_tokens_by_modality.as_deref(),
            self.total_output_tokens,
            wrote_audio,
        );
        Tokens {
            audio_in,
            text_in,
            audio_out,
            text_out: text_out.saturating_add(self.total_thought_tokens.unwrap_or(0)),
        }
    }
}

/// The audio and text tokens of one direction: from `listed` when Google
/// gave it, and otherwise all of `total` as audio when `audio` is true and
/// as text when it is not.
fn split(listed: Option<&[ByModality]>, total: Option<u64>, audio: bool) -> (u64, u64) {
    let Some(listed) = listed else {
        let total = total.unwrap_or(0);
        return if audio { (total, 0) } else { (0, total) };
    };
    let of = |name: &str| {
        listed
            .iter()
            .filter(|entry| entry.modality.as_deref() == Some(name))
            .filter_map(|entry| entry.tokens)
            .fold(0_u64, u64::saturating_add)
    };
    (of("audio"), of("text"))
}

/// What a completed interaction holds: the parts of what the model produced
/// and the tokens Google counted, when the answer gives them.
pub(super) struct Answer<'a> {
    /// The parts of what the model produced, in the order of their steps.
    pub(super) parts: Vec<Content<'a>>,
    /// The tokens Google counted; `None` when the answer has no `usage`.
    pub(super) tokens: Option<Tokens>,
}

/// One step of an interaction.
#[derive(Deserialize)]
struct Step<'a> {
    #[serde(rename = "type", borrow)]
    kind: Cow<'a, str>,
    #[serde(borrow, default)]
    content: Option<Vec<Content<'a>>>,
}

/// One part of what a step holds: text with its annotations, or audio.
#[derive(Deserialize)]
pub(super) struct Content<'a> {
    /// `text` or `audio`, among others.
    #[serde(rename = "type", borrow)]
    pub(super) kind: Cow<'a, str>,
    /// The text of a text part.
    #[serde(borrow, default)]
    pub(super) text: Option<Borrowed<'a>>,
    /// The base64 of an audio part.
    #[serde(borrow, default)]
    pub(super) data: Option<Borrowed<'a>>,
    /// The annotations of a text part, such as the timing of each word.
    #[serde(default)]
    pub(super) annotations: Option<Vec<Value>>,
}

/// What the interaction `body`, which came with the successful `status`,
/// holds: every content of every step of the type `model_output`, in order,
/// and the tokens of its `usage`, read for a request that goes `way`.
///
/// # Errors
///
/// Returns an `InvalidResponse` error, with fixed text, when `body` is not
/// an interaction that can be read or has no status, and an `Upstream` error
/// when its status is not `completed` (`failed`, `cancelled`, `incomplete`,
/// `in_progress`, `requires_action` or `requires_continuation`): such an
/// interaction holds no whole answer.
pub(super) fn outputs(status: u16, body: &[u8], way: Way) -> Result<Answer<'_>, ProviderError> {
    let unreadable = || {
        invalid_response(
            status,
            "the provider's answer is not an interaction that can be read",
        )
    };
    let interaction: Interaction<'_> = serde_json::from_slice(body).map_err(|_| unreadable())?;
    match interaction.status.as_ref().map(Borrowed::as_str) {
        Some(COMPLETED) => {}
        Some(_) => {
            return Err(ProviderError::new(
                ErrorKind::Upstream,
                "the provider did not complete the request",
            )
            .with_status(status));
        }
        None => return Err(unreadable()),
    }
    let tokens = interaction.usage.as_ref().map(|usage| usage.tokens(way));
    let parts = interaction
        .steps
        .unwrap_or_default()
        .into_iter()
        .filter(|step| step.kind == MODEL_OUTPUT)
        .flat_map(|step| step.content.unwrap_or_default())
        .collect();
    Ok(Answer { parts, tokens })
}
