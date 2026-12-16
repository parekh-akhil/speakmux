//! A request as the engine sees it: something that can be checked against
//! the limits of any target of its kind and sent to it, with the model of
//! that target. Both kinds of request go through the one loop of the
//! [`engine`](super::engine) this way.
//!
//! A text-to-speech request whose text is longer than a target accepts is
//! sent to that target in pieces ([`Call::pieces`]), each a request of its
//! own, and the answers are joined.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use super::limits::{Limits, Spoken, check_stt, check_tts, spoken};
use crate::config::{ChunkingConfig, LanguageConfig};
use crate::speech::{
    ErrorKind, ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest,
    Voice, join,
};

/// A call to a provider that is under way.
pub(super) type Calling<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// One request, as something that can be sent to any target of its kind.
pub(super) trait Call<P, T>: Send + Sync {
    /// Checks the request against what a target accepts: its `limits`, the
    /// `voices` it offers (empty when not checked) and the settings of
    /// `[chunking]` and `[language]`. The error is the refusal.
    fn check(
        &self,
        limits: &Limits,
        voices: &[Voice],
        chunking: &ChunkingConfig,
        language: &LanguageConfig,
    ) -> Result<(), ProviderError>;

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

impl Call<Arc<dyn SttProvider>, Transcript> for Transcribe {
    fn check(
        &self,
        limits: &Limits,
        _: &[Voice],
        _: &ChunkingConfig,
        language: &LanguageConfig,
    ) -> Result<(), ProviderError> {
        check_stt(limits, &self.0, language)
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
        chunking: &ChunkingConfig,
        language: &LanguageConfig,
    ) -> Result<(), ProviderError> {
        check_tts(limits, &self.0, Some(voices), chunking, language)
    }

    fn call<'a>(&self, provider: &'a Arc<dyn TtsProvider>, model: &str) -> Calling<'a, Speech> {
        provider.synthesize(with_text(&self.0, model, &self.0.input))
    }

    /// The pieces [`spoken`] gives: each piece a request that borrows the
    /// whole request and its own slice of the text, so building them copies
    /// no text at all.
    fn pieces(
        &self,
        limits: &Limits,
        chunking: &ChunkingConfig,
    ) -> Option<Pieces<'_, Arc<dyn TtsProvider>, Speech>> {
        let Ok(Spoken::InPieces(texts)) = spoken(limits, &self.0, chunking) else {
            return None;
        };
        let whole = &self.0;
        let calls = texts
            .into_iter()
            .map(|text| Box::new(Piece { whole, text }) as Box<dyn Call<_, _>>)
            .collect();
        Some(Pieces {
            calls,
            join: joined,
        })
    }
}

/// One piece of the text of a text-to-speech request: the request `whole`
/// with `text` in place of its text.
struct Piece<'r> {
    whole: &'r TtsRequest,
    text: &'r str,
}

impl Call<Arc<dyn TtsProvider>, Speech> for Piece<'_> {
    /// A piece was cut from a request that passed the check: it is not
    /// checked again.
    fn check(
        &self,
        _: &Limits,
        _: &[Voice],
        _: &ChunkingConfig,
        _: &LanguageConfig,
    ) -> Result<(), ProviderError> {
        Ok(())
    }

    fn call<'a>(&self, provider: &'a Arc<dyn TtsProvider>, model: &str) -> Calling<'a, Speech> {
        provider.synthesize(with_text(self.whole, model, self.text))
    }
}

/// `request` asking for `model` and speaking `text`. Only `text` is copied
/// of the text: the request's own is never cloned.
fn with_text(request: &TtsRequest, model: &str, text: &str) -> TtsRequest {
    let TtsRequest {
        model: _,
        input: _,
        voice,
        language,
        format,
        speed,
        instructions,
    } = request;
    TtsRequest {
        model: model.to_owned(),
        input: text.to_owned(),
        voice: voice.clone(),
        language: language.clone(),
        format: *format,
        speed: *speed,
        instructions: instructions.clone(),
    }
}

/// The speech of the pieces joined. Pieces that cannot be joined, such as
/// WAV of two sample rates, are an answer that cannot be used: an
/// `InvalidResponse` error with the reason.
fn joined(pieces: &[Speech]) -> Result<Speech, ProviderError> {
    join(pieces).map_err(|error| ProviderError::new(ErrorKind::InvalidResponse, error.to_string()))
}
