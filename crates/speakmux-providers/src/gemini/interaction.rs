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
//! `model_output`. Strings are borrowed from the answer where they hold no
//! JSON escape, so the base64 of a speech answer is not copied before it is
//! decoded. An optional string is read through [`Borrowed`]: serde borrows a
//! bare `Cow<str>` marked `borrow`, but copies one inside an `Option`.

use std::borrow::Cow;

use serde::Deserialize;
use serde_json::Value;
use speakmux_core::speech::{ErrorKind, ProviderError};

use super::error::invalid_response;

/// The status of an interaction that has its whole answer.
const COMPLETED: &str = "completed";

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

/// The parts of what the model produced, in the order of their steps: every
/// content of every step of the type `model_output` of the interaction
/// `body`, which came with the successful `status`.
///
/// # Errors
///
/// Returns an `InvalidResponse` error, with fixed text, when `body` is not
/// an interaction that can be read or has no status, and an `Upstream` error
/// when its status is not `completed` (`failed`, `cancelled`, `incomplete`,
/// `in_progress`, `requires_action` or `requires_continuation`): such an
/// interaction holds no whole answer.
pub(super) fn outputs(status: u16, body: &[u8]) -> Result<Vec<Content<'_>>, ProviderError> {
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
    Ok(interaction
        .steps
        .unwrap_or_default()
        .into_iter()
        .filter(|step| step.kind == MODEL_OUTPUT)
        .flat_map(|step| step.content.unwrap_or_default())
        .collect())
}
