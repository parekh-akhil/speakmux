//! The settings of the gateway that hold for every chain alike.

use std::fmt;

use crate::config::{ChunkingConfig, Config, LanguageConfig, StreamingConfig, VoicesConfig};

/// The sections of a configuration that no chain can override and that a
/// chain needs for each request. The chains built from one configuration
/// share one of these.
///
/// `Debug` says whether voice aliases are on, and names no alias and no
/// voice.
#[derive(Clone, Default)]
pub struct GatewaySettings {
    /// `[chunking]`: whether text over a target's `max_chars` may be spoken
    /// in pieces, and in how many at most, or is refused for that target.
    pub chunking: ChunkingConfig,
    /// `[streaming]`: how long speech that is sent on as it is made may be
    /// silent.
    pub streaming: StreamingConfig,
    /// `[language]`: whether a target whose model lists its languages is
    /// refused a request in another one.
    pub language: LanguageConfig,
    /// `[voices]`: the aliases, names that stand for a voice of each target.
    pub voices: VoicesConfig,
}

impl From<&Config> for GatewaySettings {
    fn from(config: &Config) -> Self {
        Self {
            chunking: config.chunking,
            streaming: config.streaming,
            language: config.language.clone(),
            voices: config.voices.clone(),
        }
    }
}

impl fmt::Debug for GatewaySettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GatewaySettings")
            .field("chunking", &self.chunking)
            .field("streaming", &self.streaming)
            .field("language", &self.language)
            .field("aliases_enabled", &self.voices.enabled)
            .finish_non_exhaustive()
    }
}
