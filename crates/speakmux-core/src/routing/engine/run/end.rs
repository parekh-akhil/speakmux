//! The end of a run that got no answer and was not stopped: the one try
//! when every target is cooling down, and the error the request ends with.

use std::sync::Arc;

use super::Run;
use crate::routing::call::Ready;
use crate::routing::health::{Cause, State};
use crate::routing::pick::Pick;
use crate::routing::trace::{ChainError, Routed};
use crate::speech::{ErrorKind, ProviderError};

/// The error of a request no target was called for, because the keys that
/// could serve it were rejected before.
const REJECTED_KEYS: &str = "every key that could serve the request was rejected by its provider \
                             and is set aside";

/// What the failed calls of a request have in common: a call cut by a
/// deadline, and a target that failed between its pieces or whose pieces
/// could not be joined, count as failed calls; a refusal by the limits is
/// no call and does not count.
#[derive(Default)]
pub(super) enum Failures {
    /// No call failed.
    #[default]
    None,
    /// Every failed call had the code of this error, the last one's.
    Same(ProviderError),
    /// Two failed calls had different codes.
    Mixed,
}

impl Failures {
    /// Counts one more failed call, which failed with `error`.
    pub(super) fn add(&mut self, error: &ProviderError) {
        *self = match std::mem::take(self) {
            Self::None => Self::Same(error.clone()),
            Self::Same(seen) if seen.code() == error.code() => Self::Same(error.clone()),
            Self::Same(_) | Self::Mixed => Self::Mixed,
        };
    }

    /// The error of the last failed call, when every failed call had its
    /// code and that code may end a request ([`may_end_a_request`]).
    fn shared(self) -> Option<ProviderError> {
        match self {
            Self::Same(error) if may_end_a_request(error.kind()) => Some(error),
            Self::Same(_) | Self::None | Self::Mixed => None,
        }
    }
}

/// Whether a failure of `kind`, shared by every failed call, is the end of
/// a request. Every kind is, but `InvalidRequest`: a provider's
/// `invalid_request` that let the chain move on came from a target that
/// does not know its model (any other stops the chain), which says the
/// targets ran out, not that the request was wrong.
fn may_end_a_request(kind: ErrorKind) -> bool {
    match kind {
        ErrorKind::Auth
        | ErrorKind::Quota
        | ErrorKind::Timeout
        | ErrorKind::Transport
        | ErrorKind::InvalidResponse
        | ErrorKind::Upstream
        | ErrorKind::UnsupportedCapability
        | ErrorKind::UnsupportedLanguage
        | ErrorKind::UnsupportedFormat
        | ErrorKind::InputTooLarge => true,
        ErrorKind::InvalidRequest => false,
    }
}

impl<'a, P, T> Run<'a, P, T> {
    /// After the last step: if no call was made because every target that
    /// was not refused is cooling down, one of them is tried after all,
    /// within the time of its step; then the request is over.
    pub(super) async fn after_the_last_step(mut self) -> Result<Routed<T>, ChainError> {
        if !self.called
            && self.now < self.end
            && let Some((pick, call)) = self.soonest()
        {
            let window = self.window(pick.step);
            if let Some(routed) = self.attempt(pick, window, call.as_ref()).await? {
                return Ok(routed);
            }
        }
        Err(self.out())
    }

    /// Among the skipped targets that the health tracker holds to be worth
    /// a try, the one whose cooldown ends soonest; the earliest in the
    /// chain when two end together. With it, what is sent to it.
    fn soonest(&self) -> Option<(Pick<'a, P>, Ready<'a, P, T>)> {
        self.skipped
            .iter()
            .filter(|skipped| skipped.state.worth_a_try())
            .min_by_key(|skipped| skipped.until)
            .map(|skipped| (skipped.pick, Arc::clone(&skipped.call)))
    }

    /// Whether no call was made because the key of every target that could
    /// be sent the request is set aside as rejected.
    fn only_rejected_keys(&self) -> bool {
        let rejected = |state: State| {
            matches!(
                state,
                State::CoolingDown {
                    cause: Cause::Auth,
                    ..
                }
            )
        };
        !self.called
            && !self.skipped.is_empty()
            && self.skipped.iter().all(|skipped| rejected(skipped.state))
    }

    /// The error of a request that got no answer and was not stopped, the
    /// first that holds of: no call was made and only rejected keys are
    /// left, which ends the request as the calls that found them rejected
    /// did; no call was made, so every attempt is a refusal by the limits
    /// and the first refusal ends the request; the chain's deadline has
    /// passed; every failed call failed with one code that may end a
    /// request; and otherwise the chain is exhausted.
    fn out(self) -> ChainError {
        let only_rejected_keys = self.only_rejected_keys();
        let attempts = self.attempts;
        if only_rejected_keys {
            let error = ProviderError::new(ErrorKind::Auth, REJECTED_KEYS);
            return ChainError::AllFailed { error, attempts };
        }
        if !self.called
            && let Some(error) = self.refused
        {
            return ChainError::Refused { error, attempts };
        }
        if self.now >= self.end {
            return ChainError::Deadline { attempts };
        }
        match self.failures.shared() {
            Some(error) => ChainError::AllFailed { error, attempts },
            None => ChainError::Exhausted { attempts },
        }
    }
}
