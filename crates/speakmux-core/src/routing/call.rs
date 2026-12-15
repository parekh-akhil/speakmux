//! A request as the engine sees it: something that can be checked against
//! the limits of any target of its kind and sent to it, with the model of
//! that target. Both kinds of request go through the one loop of the
//! [`engine`](super::engine) this way.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use super::limits::{Limits, check_stt, check_tts};
use crate::speech::{
    ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest, Voice,
};

/// A call to a provider that is under way.
pub(super) type Calling<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// One request, as something that can be sent to any target of its kind.
pub(super) trait Call<P, T>: Sync {
    /// Checks the request against what a target accepts: its `limits`, the
    /// `voices` it offers (empty when not checked) and whether `[chunking]`
    /// is on. The error is the refusal.
    fn check(&self, limits: &Limits, voices: &[Voice], chunking: bool)
    -> Result<(), ProviderError>;

    /// Sends the request to `provider`, asking for `model`.
    fn call<'a>(&self, provider: &'a P, model: &str) -> Calling<'a, T>;
}

/// A speech-to-text request.
pub(super) struct Transcribe(pub(super) SttRequest);

impl Call<Arc<dyn SttProvider>, Transcript> for Transcribe {
    fn check(&self, limits: &Limits, _: &[Voice], _: bool) -> Result<(), ProviderError> {
        check_stt(limits, &self.0)
    }

    fn call<'a>(&self, provider: &'a Arc<dyn SttProvider>, model: &str) -> Calling<'a, Transcript> {
        // The clip is shared, not copied, by the clone.
        provider.transcribe(SttRequest {
            model: model.to_owned(),
            ..self.0.clone()
        })
    }
}

/// A text-to-speech request.
pub(super) struct Synthesize(pub(super) TtsRequest);

impl Call<Arc<dyn TtsProvider>, Speech> for Synthesize {
    fn check(
        &self,
        limits: &Limits,
        voices: &[Voice],
        chunking: bool,
    ) -> Result<(), ProviderError> {
        check_tts(limits, &self.0, Some(voices), chunking)
    }

    fn call<'a>(&self, provider: &'a Arc<dyn TtsProvider>, model: &str) -> Calling<'a, Speech> {
        provider.synthesize(TtsRequest {
            model: model.to_owned(),
            ..self.0.clone()
        })
    }
}
