//! A request as the engine sees it: something that can be checked against
//! the limits of any target of its kind and sent to it, with the model of
//! that target. Both kinds of request go through the one loop of the
//! [`engine`](super::engine) this way.
//!
//! A text-to-speech request whose text is longer than a target accepts is
//! sent to that target in pieces ([`Call::pieces`]), each a request of its
//! own, and the answers are joined.

use std::future::Future;
use std::num::NonZeroUsize;
use std::pin::Pin;
use std::sync::Arc;

use super::limits::{Limits, check_stt, check_tts};
use crate::speech::{
    ErrorKind, ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest,
    Voice, can_join, join, split,
};

/// A call to a provider that is under way.
pub(super) type Calling<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// One request, as something that can be sent to any target of its kind.
pub(super) trait Call<P, T>: Send + Sync {
    /// Checks the request against what a target accepts: its `limits`, the
    /// `voices` it offers (empty when not checked) and whether `[chunking]`
    /// is on. The error is the refusal.
    fn check(&self, limits: &Limits, voices: &[Voice], chunking: bool)
    -> Result<(), ProviderError>;

    /// Sends the request to `provider`, asking for `model`.
    fn call<'a>(&self, provider: &'a P, model: &str) -> Calling<'a, T>;

    /// The pieces the request is sent in to a target with `limits`, when it
    /// is over them and `chunking` is on; `None` when it is sent whole.
    fn pieces(&self, _limits: &Limits, _chunking: bool) -> Option<Pieces<'_, P, T>> {
        None
    }
}

/// A request cut into pieces for one target: each piece is sent as a request
/// of its own, in order, and `join` makes one answer of their answers.
pub(super) struct Pieces<'a, P, T> {
    pub(super) calls: Vec<Box<dyn Call<P, T> + 'a>>,
    pub(super) join: fn(&[T]) -> Result<T, ProviderError>,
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

    /// The text split at `max_chars` ([`split`]) when it is longer, chunking
    /// is on and speech in the requested format can be joined ([`can_join`]):
    /// each piece the same request with that piece as its text.
    fn pieces(
        &self,
        limits: &Limits,
        chunking: bool,
    ) -> Option<Pieces<'_, Arc<dyn TtsProvider>, Speech>> {
        let max = usize::try_from(limits.max_chars?).ok()?;
        let max = NonZeroUsize::new(max)?;
        let text = &self.0.input;
        if !chunking || !can_join(self.0.format) || text.chars().nth(max.get()).is_none() {
            return None;
        }
        let calls = split(text, max)
            .into_iter()
            .map(|piece| {
                let request = TtsRequest {
                    input: piece.to_owned(),
                    ..self.0.clone()
                };
                Box::new(Synthesize(request)) as Box<dyn Call<_, _>>
            })
            .collect();
        Some(Pieces {
            calls,
            join: joined,
        })
    }
}

/// The speech of the pieces joined. Pieces that cannot be joined, such as
/// WAV of two sample rates, are an answer that cannot be used: an
/// `InvalidResponse` error with the reason.
fn joined(pieces: &[Speech]) -> Result<Speech, ProviderError> {
    join(pieces).map_err(|error| ProviderError::new(ErrorKind::InvalidResponse, error.to_string()))
}
