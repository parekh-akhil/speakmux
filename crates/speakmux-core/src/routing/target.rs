//! The name of a target, shared by the parts that keep something per target.

/// One target: a provider entry, one of its credentials and a model.
///
/// It names the target and holds nothing secret: the credential is its place
/// in the entry's list of credentials, not the credential itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TargetId {
    /// The name of the provider entry in the configuration.
    pub provider: String,
    /// The place of the credential in the entry's list, from 0.
    pub credential: usize,
    /// The model, as the provider names it.
    pub model: String,
}
