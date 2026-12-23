//! The calls of a run: one target called until it answers or no further
//! call can be made, and what each call tells health, the selectors and
//! the trace.

use std::time::Duration;

use tokio::time::Instant;

use super::{Run, Window, answered, cut_by_the_deadline};
use crate::routing::call::Call;
use crate::routing::pick::Pick;
use crate::routing::select::Timing;
use crate::routing::trace::Attempt;
use crate::speech::ProviderError;

impl<'a, P, T> Run<'a, P, T> {
    /// Sends `call` to one target until it answers or no further call can
    /// be made. The error is the one of the last call.
    pub(super) async fn call_with_retries(
        &mut self,
        pick: Pick<'a, P>,
        window: Window,
        call: &dyn Call<P, T>,
    ) -> Result<T, ProviderError> {
        let mut made = 0_u32;
        loop {
            let error = match self.call_once(pick, window, call).await {
                Ok(value) => return Ok(value),
                Err(error) => error,
            };
            made = made.saturating_add(1);
            let left = window.end.saturating_duration_since(self.now);
            let Some(wait) = self.chain.retry.next_wait(made, &error, left, self.jitter) else {
                return Err(error);
            };
            tokio::time::sleep(wait).await;
            self.now = Instant::now();
            // The policy gives only a wait shorter than `left`, but a timer
            // ends on a whole millisecond and may end late. No call starts
            // when the step's time is over.
            if self.now >= window.end {
                return Err(error);
            }
        }
    }

    /// Makes one call, cut when the time of `window` is over, and records
    /// how it went: in the trace, among the failed calls of the request, and
    /// with health and the selectors. They get the latency of an answer; of
    /// a failure the error, or the whole time of the step and whether the
    /// error says it is the provider's fault; and of a call that was cut
    /// the time it was given and the whole time of the step.
    ///
    /// A call for one piece of text in pieces differs in two ways. Its
    /// answer is not told to health or the selectors: its latency is added
    /// to the time of the target's pieces, and its start is kept as the
    /// start of the target's latest answer, which they hear of once the
    /// whole text is spoken. And a cut counts as a cut of the whole text:
    /// with the time the target had, and the moment, when its first piece
    /// started.
    async fn call_once(
        &mut self,
        pick: Pick<'a, P>,
        window: Window,
        call: &dyn Call<P, T>,
    ) -> Result<T, ProviderError> {
        let began = self.now;
        self.called = true;
        let had = window.end.saturating_duration_since(began);
        let calling = call.call(pick.provider, &pick.id.model);
        let ended = tokio::time::timeout_at(window.end, calling).await;
        self.now = Instant::now();
        let latency = self.now.saturating_duration_since(began);
        let result = match ended {
            Ok(Ok(value)) => {
                self.record_answer(pick, began, latency);
                Ok(value)
            }
            Ok(Err(error)) => {
                self.failed(pick, window, &error, began);
                Err(error)
            }
            Err(_) => {
                let (had, began) = self
                    .split
                    .map_or((had, began), |split| (split.had, split.began));
                self.cut(pick, window, had, began);
                Err(cut_by_the_deadline())
            }
        };
        let target = pick.id.clone();
        let attempt = match &result {
            Ok(_) => Attempt::answered(target, latency),
            Err(error) => {
                self.failures.add(error);
                Attempt::failed(target, error.clone(), latency)
            }
        };
        self.attempts.push(attempt);
        result
    }

    /// Records an answer of the target of `pick` to a call that began at
    /// `began` and took `latency`: told to health and the selectors at
    /// once, or, for a piece of text in pieces, kept for the end of the
    /// text. Health does not hear of the first sound of a stream here.
    fn record_answer(&mut self, pick: Pick<'a, P>, began: Instant, latency: Duration) {
        match &mut self.split {
            Some(split) => {
                split.spent = split.spent.saturating_add(latency);
                split.last = began;
            }
            None => {
                let timing = self.request.timing();
                // Speech that has only begun may still break: it tells
                // health itself when it is over.
                if timing == Timing::Whole {
                    self.chain.health.record_success(pick.id, began, self.now);
                }
                answered(pick, timing, latency);
            }
        }
    }

    /// Tells health and the selectors that a call to the target of `pick`,
    /// which began at `began` and was given `had`, was cut.
    pub(super) fn cut(&self, pick: Pick<'a, P>, window: Window, had: Duration, began: Instant) {
        let health = &self.chain.health;
        health.record_cut(pick.id, had, window.whole, began, self.now);
        let timing = self.request.timing();
        let step = pick.step.selectors.of(timing);
        step.record_cut(pick.key, had, window.whole);
        let written = pick.written.selectors.of(timing);
        written.record_cut(pick.id, had, window.whole);
    }

    /// Tells health and the selectors that the target of `pick` failed with
    /// `error`, in a call that began at `began`: the error, the whole time
    /// of the step and whether the error says it is the provider's fault.
    pub(super) fn failed(
        &self,
        pick: Pick<'a, P>,
        window: Window,
        error: &ProviderError,
        began: Instant,
    ) {
        self.chain
            .health
            .record_failure(pick.id, error, began, self.now);
        let fault = error.is_providers_fault();
        let timing = self.request.timing();
        let step = pick.step.selectors.of(timing);
        step.record_failure(pick.key, window.whole, fault);
        let written = pick.written.selectors.of(timing);
        written.record_failure(pick.id, window.whole, fault);
    }
}
