//! What a chain says about voices: those its targets list, and the aliases
//! that have one there.

use std::collections::BTreeSet;

use super::{Chain, Steps};
use crate::routing::target::TargetId;
use crate::routing::voices::names_with_a_voice;
use crate::speech::Voice;

impl Chain {
    /// The voices of each written target of a text-to-speech chain, in the
    /// order of the configuration, each target once, under its first
    /// credential: the lists a request's voice is checked against. A list is
    /// empty when none is known, and then the voice is not checked. A
    /// speech-to-text chain gives nothing.
    #[must_use]
    pub fn voices(&self) -> Vec<(&TargetId, &[Voice])> {
        let Steps::Tts(steps) = &self.steps else {
            return Vec::new();
        };
        let mut seen = BTreeSet::new();
        steps
            .iter()
            .flat_map(|step| step.keys.iter().zip(&step.written))
            .filter(|(key, _)| seen.insert((&key.provider, &key.model)))
            .map(|(key, written)| (key, written.voices.as_slice()))
            .collect()
    }

    /// The names of the voice aliases that have a voice, for any language,
    /// on at least one target of a text-to-speech chain, sorted. Empty when
    /// `[voices]` has `enabled` off, and for a speech-to-text chain.
    #[must_use]
    pub fn aliases(&self) -> Vec<&str> {
        let Steps::Tts(steps) = &self.steps else {
            return Vec::new();
        };
        let targets: Vec<_> = steps
            .iter()
            .flat_map(|step| &step.written)
            .map(|written| &written.target)
            .collect();
        names_with_a_voice(&self.settings.voices, &targets)
    }

    /// The speech formats a text-to-speech chain can answer in: those its
    /// targets' models list as their `output_formats`, together, sorted,
    /// each once. Empty when a target's model lists none, because then any
    /// format may be asked of it, and for a speech-to-text chain.
    #[must_use]
    pub fn speech_formats(&self) -> Vec<&str> {
        let Steps::Tts(steps) = &self.steps else {
            return Vec::new();
        };
        let mut formats = BTreeSet::new();
        for written in steps.iter().flat_map(|step| &step.written) {
            if written.limits.output_formats.is_empty() {
                return Vec::new();
            }
            formats.extend(written.limits.output_formats.iter().map(String::as_str));
        }
        formats.into_iter().collect()
    }

    /// Whether a target of a speech-to-text chain transcribes speech while
    /// it is spoken: its adapter opens live sessions, and its manifest does
    /// not say that the model takes clips only.
    #[must_use]
    pub fn hears_live(&self) -> bool {
        let Steps::Stt(steps) = &self.steps else {
            return false;
        };
        steps.iter().flat_map(|step| &step.written).any(|written| {
            !written.limits.no_live && written.providers.iter().any(|one| one.hears_live())
        })
    }
}
