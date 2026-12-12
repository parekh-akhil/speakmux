//! The name of a target, shared by the parts that keep something per target.

use std::fmt;

use crate::config::TargetRef;

/// One target: a provider entry, one of its credentials and a model.
///
/// It names the target and holds nothing secret: the credential is its place
/// in the entry's list of credentials, not the credential itself.
///
/// # How it prints
///
/// `Display` gives the target as a step writes it, `provider/model`, for the
/// first credential of the entry. For a later credential it adds `#` and the
/// number of the credential counted from 1: the second credential of `groq`
/// with the model `whisper-large-v3` prints as `groq/whisper-large-v3#2`.
/// This is the form a `chain_exhausted` message and the attempts of a
/// request show. It is made of the entry name, the model and a number, and
/// never of a credential.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TargetId {
    /// The name of the provider entry in the configuration.
    pub provider: String,
    /// The place of the credential in the entry's list, from 0.
    pub credential: usize,
    /// The model, as the provider names it.
    pub model: String,
}

impl TargetId {
    /// The target that `written`, a target as a step writes it, stands for
    /// with the credential at place `credential` of its provider entry's
    /// list, counted from 0.
    #[must_use]
    pub fn of(written: &TargetRef, credential: usize) -> Self {
        Self {
            provider: written.provider.clone(),
            credential,
            model: written.model.clone(),
        }
    }
}

impl fmt::Display for TargetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.provider, self.model)?;
        match self.credential {
            0 => Ok(()),
            // A wider number, so that the largest place does not overflow
            // when 1 is added.
            place => write!(f, "#{}", place as u128 + 1),
        }
    }
}

/// The targets that `written`, a target as a step writes it, stands for when
/// its provider entry holds `credentials` credentials: one target for each,
/// in the order of the entry's list. This is the one rule by which a chain
/// and a report on a configuration expand a written target.
#[must_use]
pub fn expand(written: &TargetRef, credentials: usize) -> Vec<TargetId> {
    (0..credentials)
        .map(|credential| TargetId::of(written, credential))
        .collect()
}
