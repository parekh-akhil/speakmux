//! A transcript that is sent on while it is found: what the engine opens,
//! and what happens to it after its first words.
//!
//! It goes as streamed speech does ([`stream`](super::stream)). The call to
//! a target ends at the first words, which are the commit point: until then
//! a failure is retried or falls back as that of any call, and from then on
//! the transcript belongs to that target, because another would write the
//! same words in another way. The longest wait for more is `[streaming]
//! idle_timeout_ms`, and an error breaks the transcript: nothing follows it.
//!
//! Health hears of the transcript when it is over: an answer when it ended
//! well or its reader left, a failure when it broke.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::call::{Call, Calling, Ready, Request, Transcribe};
use super::chain::{Chain, GatewaySettings, Steps, Written};
use super::engine::Run;
use super::health::HealthTracker;
use super::select::Timing;
use super::target::TargetId;
use super::time::Jitter;
use super::trace::{Attempt, ChainError, Routed};
use crate::config::ChainKind;
use crate::speech::{
    ErrorKind, ProviderError, SttProvider, SttRequest, Transcript, TranscriptPart,
    TranscriptSource, TranscriptStream,
};

const SILENT: &str = "the provider sent no more of the transcript in time";

impl Chain {
    /// Transcribes a clip with the first target of the chain that begins to
    /// answer, and gives the text as it is found. Until the first words the
    /// request goes through the chain as [`transcribe`](Self::transcribe)
    /// takes it, with the same errors; [`Routed::latency`] is the time to
    /// the first words. A provider that answers only at the end gives its
    /// whole text at once.
    ///
    /// # Errors
    ///
    /// As [`transcribe`](Self::transcribe).
    pub async fn transcribe_stream(
        &self,
        request: SttRequest,
        jitter: &dyn Jitter,
    ) -> Result<Routed<StreamedTranscript>, ChainError> {
        let Steps::Stt(steps) = &self.steps else {
            return Err(self.wrong_kind(ChainKind::Stt));
        };
        let routed = Run::new(self, jitter, &Open(Transcribe(request)))
            .through(steps)
            .await?;
        let Opened {
            began,
            as_made,
            source,
            first,
        } = routed.value;
        Ok(Routed {
            value: StreamedTranscript {
                health: Arc::clone(&self.health),
                target: routed.target.clone(),
                idle: self.settings.streaming.idle_timeout(),
                began,
                as_made,
                source,
                first: Some(first),
                over: false,
                transcript: None,
                broke: None,
            },
            target: routed.target,
            attempts: routed.attempts,
            latency: routed.latency,
        })
    }
}

/// A request for a transcript that is sent on as it is found.
struct Open(Transcribe);

impl Request<Arc<dyn SttProvider>, Opened> for Open {
    fn for_target<'r>(
        &'r self,
        target: &Written<Arc<dyn SttProvider>>,
        settings: &'r GatewaySettings,
    ) -> Result<Ready<'r, Arc<dyn SttProvider>, Opened>, ProviderError> {
        self.0.check(target, settings)?;
        Ok(Arc::new(Opening(&self.0.0)))
    }

    fn timing(&self) -> Timing {
        Timing::First
    }
}

/// The request, which is the same for every target.
struct Opening<'r>(&'r SttRequest);

impl Call<Arc<dyn SttProvider>, Opened> for Opening<'_> {
    fn call<'a>(&self, provider: &'a Arc<dyn SttProvider>, model: &str) -> Calling<'a, Opened> {
        // The clip is shared, not copied, by the clone.
        let request = SttRequest {
            model: model.to_owned(),
            ..self.0.clone()
        };
        Box::pin(async move {
            let began = Instant::now();
            let TranscriptStream {
                as_made,
                mut source,
            } = provider.transcribe_stream(request).await?;
            let first = next(source.as_mut()).await?;
            Ok(Opened {
                began,
                as_made,
                source,
                first,
            })
        })
    }
}

/// The next part of `source` that says something.
async fn next(source: &mut dyn TranscriptSource) -> Result<TranscriptPart, ProviderError> {
    loop {
        match source.next().await? {
            TranscriptPart::Text(text) if text.is_empty() => {}
            part => return Ok(part),
        }
    }
}

/// A transcript whose first words have arrived.
struct Opened {
    began: Instant,
    as_made: bool,
    source: Box<dyn TranscriptSource>,
    first: TranscriptPart,
}

/// A transcript that is sent on as it is found, from the target that gave
/// its first words. Dropping it ends the call to the provider.
pub struct StreamedTranscript {
    health: Arc<HealthTracker>,
    target: TargetId,
    idle: Duration,
    began: Instant,
    as_made: bool,
    source: Box<dyn TranscriptSource>,
    first: Option<TranscriptPart>,
    /// It ended well, or broke: health was told.
    over: bool,
    transcript: Option<Transcript>,
    broke: Option<Attempt>,
}

impl fmt::Debug for StreamedTranscript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StreamedTranscript")
            .field("target", &self.target)
            .field("as_made", &self.as_made)
            .finish_non_exhaustive()
    }
}

impl StreamedTranscript {
    /// Whether the provider sends the text while it finds it; otherwise the
    /// answer was whole.
    #[must_use]
    pub fn as_made(&self) -> bool {
        self.as_made
    }

    /// The next text, never empty; the first is there at once. `None` once
    /// the transcript is complete, and after an error.
    ///
    /// # Errors
    ///
    /// Returns the [`ProviderError`] that broke the transcript. Of kind
    /// `Timeout` when nothing came within `[streaming] idle_timeout_ms`.
    pub async fn next(&mut self) -> Result<Option<String>, ProviderError> {
        if self.over {
            return Ok(None);
        }
        let part = match self.first.take() {
            Some(first) => Ok(first),
            None => match tokio::time::timeout(self.idle, next(self.source.as_mut())).await {
                Ok(part) => part,
                Err(_) => Err(ProviderError::new(ErrorKind::Timeout, SILENT)),
            },
        };
        match part {
            Ok(TranscriptPart::Text(text)) => Ok(Some(text)),
            Ok(TranscriptPart::Complete(transcript)) => {
                self.transcript = Some(transcript);
                self.ended_well();
                Ok(None)
            }
            Err(error) => {
                self.over = true;
                let now = Instant::now();
                self.health
                    .record_failure(&self.target, &error, self.began, now);
                self.broke = Some(Attempt::failed(
                    self.target.clone(),
                    error.clone(),
                    now.saturating_duration_since(self.began),
                ));
                Err(error)
            }
        }
    }

    /// The whole transcript, once it is complete. Its text is the one to
    /// keep.
    #[must_use]
    pub fn transcript(&self) -> Option<&Transcript> {
        self.transcript.as_ref()
    }

    /// The call that broke after the commit point, when it did.
    #[must_use]
    pub fn broke(&self) -> Option<&Attempt> {
        self.broke.as_ref()
    }

    fn ended_well(&mut self) {
        if !std::mem::replace(&mut self.over, true) {
            self.health
                .record_success(&self.target, self.began, Instant::now());
        }
    }
}

/// A reader that leaves says nothing against the target, which had answered.
impl Drop for StreamedTranscript {
    fn drop(&mut self) {
        self.ended_well();
    }
}
