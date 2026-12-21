//! What a provider billed for one call, as its own API reports it.

/// What a provider's API says it billed for one call
/// ([`SttProvider::billed_cost`](super::SttProvider::billed_cost)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BilledCost {
    /// The call was billed this many US dollars.
    Usd(f64),
    /// The provider knows the call and has not recorded its cost yet.
    Pending,
    /// The provider does not know a call of that id, with the credential
    /// that asked: it may not have recorded it yet, or it was made with
    /// another credential.
    NotFound,
}
