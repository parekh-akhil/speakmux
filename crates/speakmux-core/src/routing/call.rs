//! A request as the engine sees it: something that can be checked against
//! what any target of its kind accepts ([`Request::for_target`]), which
//! gives what is sent to that target ([`Call`]), with the model of that
//! target. Both kinds of request go through the one loop of the
//! [`engine`](super::engine) this way.
//!
//! What is sent to a text-to-speech target holds the voice found for that
//! target, so no call can be made with the name of a voice alias. A text
//! longer than the target accepts is sent in pieces ([`Call::pieces`]), each
//! a call of its own in the same voice, and the answers are joined.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use super::chain::{GatewaySettings, Written};
use super::limits::{Limits, Spoken, check_stt, check_tts, spoken};
use super::select::Timing;
use super::voices::voice_for;
use crate::config::ChunkingConfig;
use crate::speech::{
    ErrorKind, ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest,
    join,
};

/// A call to a provider that is under way.
pub(super) type Calling<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// One request, as something that can be made ready for any target of its
/// kind.
pub(super) trait Request<P, T>: Send + Sync {
    /// What is sent to `target`, when the request passes the check of what
    /// the target accepts under `settings`. The error is the refusal.
    fn for_target<'r>(
        &'r self,
        target: &Written<P>,
        settings: &'r GatewaySettings,
    ) -> Result<Ready<'r, P, T>, ProviderError>;

    /// What the time of an answer to the request is measured to.
    fn timing(&self) -> Timing {
        Timing::Whole
    }
}

/// A request that passed the check of one written target, shared by the
/// credentials of that target.
pub(super) type Ready<'r, P, T> = Arc<dyn Call<P, T> + 'r>;

/// What is sent to one target.
pub(super) trait Call<P, T>: Send + Sync {
    /// Sends the request to `provider`, asking for `model`.
    fn call<'a>(&self, provider: &'a P, model: &str) -> Calling<'a, T>;

    /// The pieces the request is sent in to a target with `limits`, when
    /// [`spoken`] says so; `None` when it is sent whole.
    fn pieces(&self, _limits: &Limits, _chunking: &ChunkingConfig) -> Option<Pieces<'_, P, T>> {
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

impl Transcribe {
    /// Checks the request against what `target` accepts.
    pub(super) fn check(
        &self,
        target: &Written<Arc<dyn SttProvider>>,
        settings: &GatewaySettings,
    ) -> Result<(), ProviderError> {
        check_stt(&target.limits, &self.0, &settings.language)
    }
}

impl Request<Arc<dyn SttProvider>, Transcript> for Transcribe {
    fn for_target<'r>(
        &'r self,
        target: &Written<Arc<dyn SttProvider>>,
        settings: &'r GatewaySettings,
    ) -> Result<Ready<'r, Arc<dyn SttProvider>, Transcript>, ProviderError> {
        self.check(target, settings)?;
        Ok(Arc::new(Clip(&self.0)))
    }
}

/// The clip of a speech-to-text request, which is the same for every target.
struct Clip<'r>(&'r SttRequest);

impl Call<Arc<dyn SttProvider>, Transcript> for Clip<'_> {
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

impl Synthesize {
    /// The voice for `target`, when the request passes the check of what the
    /// target accepts. The voice is found first and checked in its place
    /// among the checks, as the target's voice and not as the request's.
    pub(super) fn voice_for<'r>(
        &'r self,
        target: &Written<Arc<dyn TtsProvider>>,
        settings: &'r GatewaySettings,
    ) -> Result<&'r str, ProviderError> {
        let request = &self.0;
        let found = voice_for(
            &settings.voices,
            &request.voice,
            &target.target,
            request.language.as_deref(),
        );
        check_tts(
            &target.limits,
            request,
            found,
            Some(&target.voices),
            &settings.chunking,
            &settings.language,
        )
    }
}

impl Request<Arc<dyn TtsProvider>, Speech> for Synthesize {
    fn for_target<'r>(
        &'r self,
        target: &Written<Arc<dyn TtsProvider>>,
        settings: &'r GatewaySettings,
    ) -> Result<Ready<'r, Arc<dyn TtsProvider>, Speech>, ProviderError> {
        Ok(Arc::new(Utterance {
            request: &self.0,
            voice: self.voice_for(target, settings)?,
            text: &self.0.input,
        }))
    }
}

/// Text to be spoken by one target in `voice`: `text` is all of the text of
/// `request`, or one piece of it.
struct Utterance<'r> {
    request: &'r TtsRequest,
    voice: &'r str,
    text: &'r str,
}

impl Call<Arc<dyn TtsProvider>, Speech> for Utterance<'_> {
    /// Only the text spoken is copied: the text of the request is not cloned
    /// for each piece. The voice is the target's, not the request's.
    fn call<'a>(&self, provider: &'a Arc<dyn TtsProvider>, model: &str) -> Calling<'a, Speech> {
        let TtsRequest {
            model: _,
            input: _,
            voice: _,
            language,
            format,
            speed,
            instructions,
        } = self.request;
        provider.synthesize(TtsRequest {
            model: model.to_owned(),
            input: self.text.to_owned(),
            voice: self.voice.to_owned(),
            language: language.clone(),
            format: *format,
            speed: *speed,
            instructions: instructions.clone(),
        })
    }

    /// The pieces [`spoken`] gives for the text of the request: each borrows
    /// the request and its own slice of the text, so building them copies no
    /// text at all.
    fn pieces(
        &self,
        limits: &Limits,
        chunking: &ChunkingConfig,
    ) -> Option<Pieces<'_, Arc<dyn TtsProvider>, Speech>> {
        let Ok(Spoken::InPieces(texts)) = spoken(limits, self.request, chunking) else {
            return None;
        };
        let calls = texts
            .into_iter()
            .map(|text| Box::new(Utterance { text, ..*self }) as Box<dyn Call<_, _>>)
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
