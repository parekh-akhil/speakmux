//! Speech providers for speakmux.
//!
//! Each provider is one module here, in a folder that also holds its
//! `provider.toml` manifest and its tests. A vendor that speaks the OpenAI
//! audio format reuses the adapter in [`openai_compatible`] with its own base
//! URL and options. The [`registry`] builds a provider from the `kind` of a
//! configuration entry.

pub mod groq;
pub mod openai_compatible;
#[cfg(test)]
mod recording_check;
pub mod registry;
mod upstream;
