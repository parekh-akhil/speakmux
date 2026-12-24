//! Transcription of speech while it is spoken: a session a provider holds
//! open, with audio going in and words coming out at the same time.

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use tokio::time::Instant;

use super::{LengthOnly, ProviderError, Word};

/// A request to transcribe audio while it arrives. Its `Debug` output gives
/// the length of the prompt, not what it holds.
#[derive(Clone, PartialEq, Eq)]
pub struct LiveRequest {
    /// The provider's own model identifier.
    pub model: String,
    /// The language of the speech, or `None` to let the provider find it.
    pub language: Option<String>,
    /// Text that biases the transcription, for providers that accept one.
    pub prompt: Option<String>,
    /// The rate, in Hz, of the audio the client has: a provider that takes
    /// it says so in [`LiveSession::sample_rate`].
    pub sample_rate: u32,
    /// Who says where a phrase ends.
    pub turns: Turns,
}

impl fmt::Debug for LiveRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveRequest")
            .field("model", &self.model)
            .field("language", &self.language)
            .field("prompt", &self.prompt.as_deref().map(LengthOnly))
            .field("sample_rate", &self.sample_rate)
            .field("turns", &self.turns)
            .finish()
    }
}

/// Who says where a phrase ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turns {
    /// The provider, after a silence: of this many milliseconds, or of its
    /// own choice. [`LiveInput::commit`] ends a phrase too.
    Detected {
        /// The silence that ends a phrase.
        silence_ms: Option<u32>,
        /// Whether a provider that finds no pauses may take the request too,
        /// as one for [`Committed`](Self::Committed): the client did not say
        /// that it relies on them.
        optional: bool,
    },
    /// Only [`LiveInput::commit`].
    Committed,
}

/// A session a provider has opened. Its `Debug` output holds nothing of what
/// is said.
pub struct LiveSession {
    /// The rate, in Hz, of the audio the input takes.
    pub sample_rate: u32,
    /// Whether the provider ends phrases at pauses. `false` when only
    /// [`LiveInput::commit`] ends one.
    pub finds_pauses: bool,
    /// The longest the provider lets a session go on, when it says. The
    /// gateway opens another one before.
    pub lasts: Option<Duration>,
    /// Where the audio goes in.
    pub input: Box<dyn LiveInput>,
    /// Where the words come out.
    pub events: Box<dyn LiveEvents>,
}

impl fmt::Debug for LiveSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveSession")
            .field("sample_rate", &self.sample_rate)
            .field("finds_pauses", &self.finds_pauses)
            .field("lasts", &self.lasts)
            .finish_non_exhaustive()
    }
}

/// Where the audio of a live session goes in.
///
/// Each method returns the [`ProviderError`] of a connection that is lost.
/// [`LiveEvents::next`] then says why, when the provider said it.
#[async_trait]
pub trait LiveInput: Send {
    /// Sends `audio`: whole samples of mono PCM, signed 16-bit little-endian,
    /// at the rate of the session.
    ///
    /// # Errors
    ///
    /// See the trait.
    async fn audio(&mut self, audio: Bytes) -> Result<(), ProviderError>;

    /// Ends the phrase here. It is answered with exactly one
    /// [`Phrase`](LiveEvent::Phrase) that says so, with empty text when
    /// nothing was said.
    ///
    /// # Errors
    ///
    /// See the trait.
    async fn commit(&mut self) -> Result<(), ProviderError>;

    /// Keeps the session open while there is no audio to send. It is called
    /// every few seconds then; a provider that needs nothing does nothing.
    ///
    /// # Errors
    ///
    /// See the trait.
    async fn keep_open(&mut self) -> Result<(), ProviderError> {
        Ok(())
    }

    /// Says that no more audio comes. The words still to come follow, then
    /// the end of the events.
    ///
    /// # Errors
    ///
    /// See the trait.
    async fn finish(&mut self) -> Result<(), ProviderError>;
}

/// Where the words of a live session come out. Dropping it ends the session.
#[async_trait]
pub trait LiveEvents: Send {
    /// What the provider says next; `None` once it has said all, after
    /// [`LiveInput::finish`].
    ///
    /// The future may be dropped before it is done and called again: nothing
    /// is lost.
    ///
    /// # Errors
    ///
    /// Returns a [`ProviderError`] when the provider reports an error, ends
    /// the session before it was asked to, or says something that cannot be
    /// read. Nothing follows an error.
    async fn next(&mut self) -> Result<Option<LiveEvent>, ProviderError>;

    /// The ids the provider gave the session so far, as
    /// [`Transcript::provider_requests`](super::Transcript::provider_requests)
    /// says.
    fn provider_requests(&self) -> Vec<String> {
        Vec::new()
    }

    /// When the provider last said anything, words or not. `None`, the
    /// default, for a provider that may rightly say nothing for long while
    /// someone speaks. For any other the gateway ends a session that was
    /// sent speech and answers nothing for `idle_timeout_ms`.
    fn heard_from(&self) -> Option<Instant> {
        None
    }
}

/// What a provider says during a live session. Its `Debug` output gives the
/// length of a text, not what it holds.
#[derive(Clone, PartialEq)]
pub enum LiveEvent {
    /// Someone began to speak, this many seconds after the session's first
    /// audio.
    SpeechStarted {
        /// When, in seconds.
        at: f64,
    },
    /// The words of the phrase so far, which may still change. It replaces
    /// the one before it, and holds what is settled too.
    Partial {
        /// The words.
        text: String,
    },
    /// More words of the phrase, which will not change.
    Settled {
        /// The words, without those settled before. The settled texts of a
        /// phrase, one right after the other, are its text, so this one
        /// starts with the space that parts it from the one before.
        text: String,
    },
    /// The phrase is over.
    Phrase(Phrase),
}

/// A phrase that is over.
#[derive(Clone, PartialEq, Default)]
pub struct Phrase {
    /// All of its words.
    pub text: String,
    /// When each word was said, in seconds after the session's first audio;
    /// empty when the provider does not say.
    pub words: Vec<Word>,
    /// Its language, when the provider says.
    pub language: Option<String>,
    /// Whether it answers a [`commit`](LiveInput::commit).
    pub committed: bool,
}

impl fmt::Debug for LiveEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SpeechStarted { at } => write!(f, "SpeechStarted({at})"),
            Self::Partial { text } => f.debug_tuple("Partial").field(&LengthOnly(text)).finish(),
            Self::Settled { text } => f.debug_tuple("Settled").field(&LengthOnly(text)).finish(),
            Self::Phrase(phrase) => phrase.fmt(f),
        }
    }
}

impl fmt::Debug for Phrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Phrase")
            .field("text", &LengthOnly(&self.text))
            .field("words", &self.words.len())
            .field("language", &self.language)
            .field("committed", &self.committed)
            .finish()
    }
}
