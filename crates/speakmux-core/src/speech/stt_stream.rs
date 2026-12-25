//! A transcript as it is found: text that arrives in pieces.

use std::fmt;

use async_trait::async_trait;

use super::{LengthOnly, ProviderError, Transcript};

/// What a provider says of a clip while it transcribes it. Its `Debug`
/// output gives the length of a text, not what it holds.
#[derive(Clone, PartialEq)]
pub enum TranscriptPart {
    /// More of the text, to be put right after what came before.
    Text(String),
    /// The whole transcript. Nothing follows it.
    Complete(Transcript),
}

impl fmt::Debug for TranscriptPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => f.debug_tuple("Text").field(&LengthOnly(text)).finish(),
            Self::Complete(transcript) => f
                .debug_tuple("Complete")
                .field(&LengthOnly(&transcript.text))
                .finish(),
        }
    }
}

/// The transcript of one call to a provider, as it is found. Dropping it
/// ends the call.
#[async_trait]
pub trait TranscriptSource: Send {
    /// The next part. It is not called again after
    /// [`Complete`](TranscriptPart::Complete) or an error.
    ///
    /// The future may be dropped before it is done only when the source is
    /// dropped too.
    ///
    /// # Errors
    ///
    /// Returns a [`ProviderError`] when the provider reports an error, the
    /// answer ends before the transcript is complete, or a part cannot be
    /// read.
    async fn next(&mut self) -> Result<TranscriptPart, ProviderError>;
}

/// A transcript a provider has begun to answer with. Its `Debug` output
/// holds nothing of the text.
pub struct TranscriptStream {
    /// Whether the provider sends the text while it finds it. `false` for an
    /// answer that was complete before it was given here.
    pub as_made: bool,
    /// The text.
    pub source: Box<dyn TranscriptSource>,
}

impl fmt::Debug for TranscriptStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TranscriptStream")
            .field("as_made", &self.as_made)
            .finish_non_exhaustive()
    }
}

/// A whole answer: its text as one part, then the transcript.
impl From<Transcript> for TranscriptStream {
    fn from(transcript: Transcript) -> Self {
        let text = Some(transcript.text.clone()).filter(|text| !text.is_empty());
        Self {
            as_made: false,
            source: Box::new(Complete { text, transcript }),
        }
    }
}

/// A transcript that is all there.
struct Complete {
    text: Option<String>,
    transcript: Transcript,
}

#[async_trait]
impl TranscriptSource for Complete {
    async fn next(&mut self) -> Result<TranscriptPart, ProviderError> {
        Ok(match self.text.take() {
            Some(text) => TranscriptPart::Text(text),
            None => TranscriptPart::Complete(self.transcript.clone()),
        })
    }
}
