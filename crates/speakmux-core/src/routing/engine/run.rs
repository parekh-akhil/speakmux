//! One request on its way through a chain: the loop of the engine.

mod pieces;

use std::time::Duration;

use self::pieces::Split;
use tokio::time::Instant;

use crate::routing::call::Call;
use crate::routing::chain::{Chain, Step};
use crate::routing::fallback::Outcome;
use crate::routing::health::State;
use crate::routing::pick::{Pick, Unit, written};
use crate::routing::time::Jitter;
use crate::routing::trace::{Attempt, ChainError, Routed};
use crate::speech::{ErrorKind, ProviderError};

/// A target that was skipped because it is cooling down.
struct Skipped<'a, P> {
    pick: Pick<'a, P>,
    until: Instant,
    /// What the health tracker said of the target.
    state: State,
}

/// What to do with the next target of a step.
enum Next {
    /// Call it.
    Call,
    /// It is cooling down: go to the one after it.
    Skip,
    /// The step's time is over: go to the next step.
    LeaveStep,
}

/// The time of one step for one request.
#[derive(Clone, Copy)]
struct Window {
    /// The whole time of the step: what it had when it started, which is
    /// its deadline or what the chain had left, whichever is shorter.
    whole: Duration,
    /// When the step's time is over for this request: `whole` after the
    /// step started.
    end: Instant,
}

/// One request on its way through a chain.
pub(super) struct Run<'a, P, T> {
    chain: &'a Chain,
    jitter: &'a dyn Jitter,
    call: &'a dyn Call<P, T>,
    /// The time, as read when the request started and after each call and
    /// each wait. Nothing else the engine does takes time, so everything
    /// between two of those is decided at one moment: a step and its first
    /// call start together, and that call has the step's whole time.
    now: Instant,
    /// The chain's deadline for this request.
    end: Instant,
    attempts: Vec<Attempt>,
    /// Whether a target was called: a refusal by the limits is in
    /// `attempts` and is no call.
    called: bool,
    /// The first refusal by the limits, which ends a request in which no
    /// call was made.
    refused: Option<ProviderError>,
    skipped: Vec<Skipped<'a, P>>,
    /// The target being sent text in pieces, while it is.
    split: Option<Split>,
}

impl<'a, P, T> Run<'a, P, T> {
    pub(super) fn new(chain: &'a Chain, jitter: &'a dyn Jitter, call: &'a dyn Call<P, T>) -> Self {
        let now = Instant::now();
        Self {
            chain,
            jitter,
            call,
            now,
            end: now + chain.deadline,
            attempts: Vec::new(),
            called: false,
            refused: None,
            skipped: Vec::new(),
            split: None,
        }
    }

    /// Takes the request through `steps` in order.
    pub(super) async fn through(mut self, steps: &'a [Step<P>]) -> Result<Routed<T>, ChainError> {
        for step in steps {
            // A step that cannot start in time is not even ordered, so its
            // round robin stays where it is.
            if self.now >= self.end {
                break;
            }
            let window = self.window(step);
            if let Some(routed) = self.step(step, window).await? {
                return Ok(routed);
            }
        }
        self.after_the_last_step().await
    }

    /// The time of `step`, if the step starts now.
    fn window(&self, step: &Step<P>) -> Window {
        let end = (self.now + step.deadline).min(self.end);
        Window {
            whole: end.saturating_duration_since(self.now),
            end,
        }
    }

    /// Tries the targets of `step` in order. `Ok(None)` means the chain
    /// goes to its next step.
    async fn step(
        &mut self,
        step: &'a Step<P>,
        window: Window,
    ) -> Result<Option<Routed<T>>, ChainError> {
        for unit in written(step, self.jitter) {
            // A written target the step has no time for is not reached: its
            // credentials are not ordered.
            if self.now >= window.end {
                break;
            }
            // A written target its limits refuse is not reached either.
            if let Some(refused) = self.refusal(&unit) {
                match self.chain.fallback.after(&refused) {
                    Outcome::MoveOn => continue,
                    Outcome::Stop => {
                        return Err(ChainError::Stopped {
                            error: refused,
                            attempts: std::mem::take(&mut self.attempts),
                        });
                    }
                }
            }
            for pick in unit.credentials(self.jitter) {
                match self.next(pick, window) {
                    Next::Call => {}
                    Next::Skip => continue,
                    Next::LeaveStep => return Ok(None),
                }
                if let Some(routed) = self.attempt(pick, window).await? {
                    return Ok(Some(routed));
                }
            }
        }
        Ok(None)
    }

    /// What to do with `pick`, the next target of a step with the time
    /// `window`. A target that is cooling down is remembered as skipped.
    fn next(&mut self, pick: Pick<'a, P>, window: Window) -> Next {
        // The step's time never ends after the chain's, so this also holds
        // once the chain's deadline has passed.
        if self.now >= window.end {
            return Next::LeaveStep;
        }
        match self.chain.health.state(pick.id, self.now) {
            State::Available => Next::Call,
            state @ State::CoolingDown { until, .. } => {
                self.skipped.push(Skipped { pick, until, state });
                Next::Skip
            }
        }
    }

    /// Runs one target with its retries, or in pieces. `Ok(Some(_))` is the
    /// answer, `Ok(None)` means the chain moves on, and the error is the end
    /// of the request because the fallback rule said to stop.
    async fn attempt(
        &mut self,
        pick: Pick<'a, P>,
        window: Window,
    ) -> Result<Option<Routed<T>>, ChainError> {
        let call = self.call;
        let first = self.attempts.len();
        let result = match call.pieces(&pick.written.limits, &self.chain.chunking) {
            Some(pieces) => self.in_pieces(pick, window, pieces).await,
            None => self.call_with_retries(pick, window, call).await,
        };
        match result {
            Ok(value) => Ok(Some(Routed {
                value,
                target: pick.id.clone(),
                latency: answered_time(&self.attempts[first..]),
                attempts: std::mem::take(&mut self.attempts),
            })),
            Err(error) => match self.chain.fallback.after(&error) {
                Outcome::MoveOn => Ok(None),
                Outcome::Stop => Err(ChainError::Stopped {
                    error,
                    attempts: std::mem::take(&mut self.attempts),
                }),
            },
        }
    }

    /// The refusal of the written target of `unit` by its limits, if the
    /// request is over one. Limits and voices belong to the written target,
    /// not to a key, so it is checked once, before its keys are ordered. A
    /// refusal is in the trace as one attempt that took no time, under the
    /// written target with its first credential. It is not a call: health
    /// and the selectors do not hear of it, and the retry policy is not
    /// asked.
    fn refusal(&mut self, unit: &Unit<'a, P>) -> Option<ProviderError> {
        let written = unit.written;
        let refused = self
            .call
            .check(&written.limits, &written.voices, &self.chain.chunking)
            .err()?;
        self.attempts.push(Attempt {
            target: unit.key.clone(),
            outcome: Err(refused.code()),
            latency: Duration::ZERO,
        });
        if self.refused.is_none() {
            self.refused = Some(refused.clone());
        }
        Some(refused)
    }

    /// Sends `call` to one target until it answers or no further call can
    /// be made. The error is the one of the last call.
    async fn call_with_retries(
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
    /// how it went: in the trace, and with health and the selectors. They
    /// get the latency of an answer; of a failure the error, or the whole
    /// time of the step and whether the error says it is the provider's
    /// fault; and of a call that was cut the time it was given and the
    /// whole time of the step.
    ///
    /// A call for one piece of text in pieces differs in two ways. Its
    /// answer is not told to health or the selectors: its latency is added
    /// to the time of the target's pieces, which they hear of once the whole
    /// text is spoken. And a cut counts as a cut of the whole text: with the
    /// time the target had, and the moment, when its first piece started.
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
                match &mut self.split {
                    Some(split) => split.spent = split.spent.saturating_add(latency),
                    None => {
                        self.chain.health.record_success(pick.id, began, self.now);
                        answered(pick, latency);
                    }
                }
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
        self.attempts.push(Attempt {
            target: pick.id.clone(),
            outcome: result.as_ref().map(|_| ()).map_err(ProviderError::code),
            latency,
        });
        result
    }

    /// Tells health and the selectors that a call to the target of `pick`,
    /// which began at `began` and was given `had`, was cut.
    fn cut(&self, pick: Pick<'a, P>, window: Window, had: Duration, began: Instant) {
        let health = &self.chain.health;
        health.record_cut(pick.id, had, window.whole, began, self.now);
        pick.step.selector.record_cut(pick.key, had, window.whole);
        pick.written.selector.record_cut(pick.id, had, window.whole);
    }

    /// Tells health and the selectors that the target of `pick` failed with
    /// `error`, in a call that began at `began`: the error, the whole time
    /// of the step and whether the error says it is the provider's fault.
    fn failed(&self, pick: Pick<'a, P>, window: Window, error: &ProviderError, began: Instant) {
        self.chain
            .health
            .record_failure(pick.id, error, began, self.now);
        let fault = error.is_providers_fault();
        pick.step
            .selector
            .record_failure(pick.key, window.whole, fault);
        pick.written
            .selector
            .record_failure(pick.id, window.whole, fault);
    }

    /// After the last step: if no call was made because every target that
    /// was not refused is cooling down, one of them is tried after all,
    /// within the time of its step; then the request is over.
    async fn after_the_last_step(mut self) -> Result<Routed<T>, ChainError> {
        if !self.called
            && self.now < self.end
            && let Some(pick) = self.soonest()
        {
            let window = self.window(pick.step);
            if let Some(routed) = self.attempt(pick, window).await? {
                return Ok(routed);
            }
        }
        Err(self.out())
    }

    /// Among the skipped targets that the health tracker holds to be worth
    /// a try, the one whose cooldown ends soonest; the earliest in the
    /// chain when two end together.
    fn soonest(&self) -> Option<Pick<'a, P>> {
        self.skipped
            .iter()
            .filter(|skipped| skipped.state.worth_a_try())
            .min_by_key(|skipped| skipped.until)
            .map(|skipped| skipped.pick)
    }

    /// The error of a request that got no answer and was not stopped. When
    /// no call was made, every attempt is a refusal by the limits, and the
    /// first refusal is the end of the request.
    fn out(self) -> ChainError {
        if !self.called
            && let Some(error) = self.refused
        {
            return ChainError::Refused {
                error,
                attempts: self.attempts,
            };
        }
        if self.now >= self.end {
            ChainError::Deadline {
                attempts: self.attempts,
            }
        } else {
            ChainError::Exhausted {
                attempts: self.attempts,
            }
        }
    }
}

/// The time of the calls among `attempts` that answered, added up: the
/// attempts of the one target that answered, from its first call on.
fn answered_time(attempts: &[Attempt]) -> Duration {
    attempts
        .iter()
        .filter(|attempt| attempt.outcome.is_ok())
        .map(|attempt| attempt.latency)
        .fold(Duration::ZERO, Duration::saturating_add)
}

/// Tells the selectors that the target of `pick` answered in `latency`.
fn answered<P>(pick: Pick<'_, P>, latency: Duration) {
    pick.step.selector.record(pick.key, latency);
    pick.written.selector.record(pick.id, latency);
}

/// The failure the retry policy, the fallback rule and the trace get for a
/// call that was cut because the time of its step or of the chain was over.
fn cut_by_the_deadline() -> ProviderError {
    ProviderError::new(
        ErrorKind::Timeout,
        "the call did not finish before the deadline",
    )
}
