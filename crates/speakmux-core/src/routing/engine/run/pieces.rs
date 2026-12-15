//! A request sent to one target in pieces: one call after the other, each
//! with its own retries, within the one time of the step.

use std::time::Duration;

use tokio::time::Instant;

use super::{Run, Window, answered, cut_by_the_deadline};
use crate::routing::call::Pieces;
use crate::routing::pick::Pick;
use crate::routing::trace::Attempt;
use crate::speech::ProviderError;

/// What a run knows of the target it is sending text in pieces to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Split {
    /// When the target's first piece started.
    pub(super) began: Instant,
    /// The time the target had when its first piece started: what is left
    /// of the step at that moment.
    pub(super) had: Duration,
    /// The time of the calls that answered so far, added up.
    pub(super) spent: Duration,
    /// When the latest call that answered started: the start of the
    /// target's answer, once its last piece has answered.
    pub(super) last: Instant,
}

impl<'a, P, T> Run<'a, P, T> {
    /// Sends each of `pieces` to the target of `pick`, in order, and joins
    /// the answers.
    ///
    /// Each piece is a call of its own: the retry policy gives it its own
    /// count of attempts, the trace has an attempt for it with the time that
    /// piece took, and a piece that fails is told to health and the
    /// selectors as any failed call is. An answer is told to them once, for
    /// the whole text, when every piece has answered: to health as an
    /// answer to a call that began when the call that answered the last
    /// piece did, so that a cooldown that began while the target spoke its
    /// earlier pieces is ended by that later answer; and to the selectors
    /// with the time of the calls that answered added up, so that the
    /// target compares with one that spoke the text in one call. The
    /// first piece the target gives up on fails the whole target with that
    /// piece's error.
    ///
    /// All pieces share the time of the step, and a cut counts as a cut of
    /// the whole text, with the time the target had when its first piece
    /// started: a target too slow for the whole text is set aside like one
    /// too slow for a single call. No piece starts once the step's time is
    /// over. That fails the target as a cut would: one more attempt in the
    /// trace, of kind `Timeout` with no time of its own, and health and the
    /// selectors are told of a cut.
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
        self.split = Some(Split {
            began: self.now,
            had: window.end.saturating_duration_since(self.now),
            spent: Duration::ZERO,
            last: self.now,
        });
        let answers = self.each_piece(pick, window, &pieces).await;
        let split = self.split.take();
        let answers = answers?;
        match (pieces.join)(&answers) {
            Ok(value) => {
                if let Some(split) = split {
                    let health = &self.chain.health;
                    health.record_success(pick.id, split.last, self.now);
                    answered(pick, split.spent);
                }
                Ok(value)
            }
            Err(error) => {
                self.failed(pick, window, &error, self.now);
                self.no_time(pick, &error);
                Err(error)
            }
        }
    }

    /// The answers of the pieces in order, or the error of the first piece
    /// the target gave up on or that could not start in time.
    async fn each_piece(
        &mut self,
        pick: Pick<'a, P>,
        window: Window,
        pieces: &Pieces<'_, P, T>,
    ) -> Result<Vec<T>, ProviderError> {
        let mut answers = Vec::with_capacity(pieces.calls.len());
        for piece in &pieces.calls {
            if self.now >= window.end {
                let error = cut_by_the_deadline();
                if let Some(split) = self.split {
                    self.cut(pick, window, split.had, split.began);
                }
                self.no_time(pick, &error);
                return Err(error);
            }
            let answer = self.call_with_retries(pick, window, piece.as_ref()).await?;
            answers.push(answer);
        }
        Ok(answers)
    }

    /// An attempt of the target of `pick` in the trace that failed with
    /// `error` and took no time of its own; it counts among the failed
    /// calls of the request.
    fn no_time(&mut self, pick: Pick<'a, P>, error: &ProviderError) {
        self.attempts.push(Attempt {
            target: pick.id.clone(),
            outcome: Err(error.code()),
            latency: Duration::ZERO,
        });
        self.failures.add(error);
    }
}
