//! What the `model` field of a request may name: a chain of the endpoint's
//! kind, or a `provider/model` its provider entry serves on that side.

use speakmux_core::config::ChainKind;
use speakmux_core::routing::chain::Chain;

use crate::app::AppState;
use crate::error::{ApiError, Code};

/// The name of the field.
pub(crate) const MODEL: &str = "model";

/// The chain that serves a request of `kind` naming `model`: the configured
/// chain of that name, or the direct chain of `model` as `provider/model`
/// on the side `kind`. Nothing is called to find out.
///
/// # Errors
///
/// Returns `chain_kind_mismatch` when `model` names a configured chain of
/// the other kind, and `model_not_found` for anything else: a name no chain
/// has and no `provider/model` the gateway serves on the side `kind`,
/// including one it serves only on the other side.
pub(crate) fn chain<'s>(
    state: &'s AppState,
    model: &str,
    kind: ChainKind,
) -> Result<&'s Chain, ApiError> {
    if let Some(chain) = state.chain(model) {
        return if chain.kind() == kind {
            Ok(chain)
        } else {
            Err(ApiError::of(Code::ChainKindMismatch).with_param(MODEL))
        };
    }
    state
        .direct(model)
        .and_then(|direct| direct.get(kind))
        .ok_or_else(|| ApiError::of(Code::ModelNotFound).with_param(MODEL))
}
