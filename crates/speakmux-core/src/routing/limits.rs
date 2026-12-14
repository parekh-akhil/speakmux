//! What one model of a provider accepts, from its kind's manifest.
//!
//! The manifest is the one place a limit is written; [`Limits`] carries the
//! fields of one manifest model that a request is checked against before a
//! target is called.

use crate::manifest::Model;

/// The limits of one model, as its manifest writes them.
///
/// A field the manifest leaves out is no limit: `None` for a number, an
/// empty list for the formats. A model whose kind's manifest lists no models
/// of its own (an `openai_compatible` server) has no limits at all,
/// [`Limits::default`].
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
}

impl From<&Model> for Limits {
    fn from(model: &Model) -> Self {
        Self {
            max_bytes: model.max_bytes,
            max_chars: model.max_chars,
            max_clip_seconds: model.max_clip_seconds,
            input_formats: model.input_formats.clone(),
            output_formats: model.output_formats.clone(),
        }
    }
}
