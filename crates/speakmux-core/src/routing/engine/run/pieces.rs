//! A request sent to one target in pieces: one call after the other, each
//! with its own retries, within the one time of the step.

use std::time::Duration;

use super::{Run, Window, cut_by_the_deadline};
use crate::routing::call::Pieces;
use crate::routing::pick::Pick;
use crate::routing::trace::Attempt;
use crate::speech::ProviderError;

impl<'a, P, T> Run<'a, P, T> {
    /// Sends each of `pieces` to the target of `pick`, in order, and joins
    /// the answers.
    ///
    /// Each piece is a call of its own: the retry policy gives it its own
    /// count of attempts, and the trace, health and the selectors hear of it
    /// as of any call, with the time that piece took. The first piece the
    /// target gives up on fails the whole target with that piece's error.
    /// All pieces share the time of the step: no piece starts once it is
    /// over, which fails the target as a call cut by the deadline would.
    ///
    /// Answers that cannot be joined are an answer of the target that cannot
    /// be used: one more attempt in the trace, with the join's error and no
    /// time of its own, of which health and the selectors hear as of any
    /// failed call.
    pub(super) async fn in_pieces(
        &mut self,
        pick: Pick<'a, P>,
        window: Window,
        pieces: Pieces<'_, P, T>,
    ) -> Result<T, ProviderError> {
        let mut answers = Vec::with_capacity(pieces.calls.len());
        for piece in &pieces.calls {
            if self.now >= window.end {
                return Err(cut_by_the_deadline());
            }
            let answer = self.call_with_retries(pick, window, piece.as_ref()).await?;
            answers.push(answer);
        }
        (pieces.join)(&answers).inspect_err(|error| {
            self.failed(pick, window, error, self.now);
            self.attempts.push(Attempt {
                target: pick.id.clone(),
                outcome: Err(error.code()),
                latency: Duration::ZERO,
            });
        })
    }
}
