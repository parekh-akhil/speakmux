//! Speech providers for speakmux.
//!
//! Each provider is one module here, in a folder that also holds its
//! `provider.toml` manifest and its tests. A vendor that speaks the OpenAI
//! audio format, such as [`groq`] and [`openai`] itself, reuses the adapter
//! in [`openai_compatible`] with its own base URL and options; one that does not, such as [`deepgram`], [`gemini`],
//! [`gnani`] and [`sarvam`],
//! has code of its own. [`local`] has no vendor: it is the models on this
//! computer. What every HTTP adapter shares lives in file modules
//! beside them. What an app may call of a provider's own API is in
//! [`pass_through`]. Voices made from a recording are spoken with by name
//! through [`cloned`]. The language model of a voice agent is in [`chat`].
//! The [`registry`] builds a provider from the `kind` of a
//! configuration entry, and [`check`] says what is wrong with a configuration
//! file.

pub mod chat;
pub mod check;
pub mod cloned;
pub mod deepgram;
pub mod gemini;
pub mod gnani;
pub mod groq;
mod key_terms;
#[cfg(test)]
mod live_stream;
#[cfg(test)]
mod live_transcription;
pub mod local;
pub mod openai;
pub mod openai_compatible;
pub mod pass_through;
#[cfg(test)]
mod pass_through_check;
#[cfg(test)]
mod recording_check;
pub mod registry;
pub mod sarvam;
mod session;
mod socket;
mod spoken;
mod sse;
mod turns;
mod upstream;
