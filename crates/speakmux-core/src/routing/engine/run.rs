//! One request on its way through a chain: the loop of the engine.

mod call;
mod end;
mod pieces;

use std::sync::Arc;
use std::time::Duration;

use self::end::Failures;
use self::pieces::Split;
use tokio::time::Instant;

use crate::routing::call::{Call, Ready, Request};
use crate::routing::chain::{Chain, Step};
use crate::routing::fallback::Outcome;
use crate::routing::health::State;
use crate::routing::pick::{Pick, Unit, written};
use crate::routing::select::Timing;
use crate::routing::target::TargetId;
use crate::routing::time::Jitter;
use crate::routing::trace::{Attempt, ChainError, Routed};
use crate::speech::{ErrorKind, ProviderError};

/// A target that was skipped because it is cooling down.
struct Skipped<'a, P, T> {
    pick: Pick<'a, P>,
    /// What would have been sent to it.
    call: Ready<'a, P, T>,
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
pub(in crate::routing) struct Run<'a, P, T> {
    chain: &'a Chain,
    jitter: &'a dyn Jitter,
    request: &'a dyn Request<P, T>,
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
    /// What the failed calls of the request have in common.
    failures: Failures,
    skipped: Vec<Skipped<'a, P, T>>,
    /// The target being sent text in pieces, while it is.
    split: Option<Split>,
    /// A target that is not asked, as if it were not in the chain.
    without: Option<&'a TargetId>,
}

impl<'a, P, T> Run<'a, P, T> {
    pub(in crate::routing) fn new(
        chain: &'a Chain,
        jitter: &'a dyn Jitter,
        request: &'a dyn Request<P, T>,
    ) -> Self {
        let now = Instant::now();
        Self {
            chain,
            jitter,
            request,
            now,
            end: now + chain.deadline,
            attempts: Vec::new(),
            called: false,
            refused: None,
            failures: Failures::None,
            skipped: Vec::new(),
            split: None,
            without: None,
        }
    }

    /// The same request, for which `target` is not asked.
    pub(in crate::routing) fn without(mut self, target: Option<&'a TargetId>) -> Self {
        self.without = target;
        self
    }

    /// Takes the request through `steps` in order.
    pub(in crate::routing) async fn through(
        mut self,
        steps: &'a [Step<P>],
    ) -> Result<Routed<T>, ChainError> {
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
        for unit in written(step, self.request.timing(), self.jitter) {
            // A written target the step has no time for is not reached: its
            // credentials are not ordered.
            if self.now >= window.end {
                break;
            }
            // A written target its limits refuse is not reached either.
            let call = match self.ready(&unit) {
                Ok(call) => call,
                Err(refused) => match self.chain.fallback.after(&refused) {
                    Outcome::MoveOn => continue,
                    Outcome::Stop => {
                        return Err(ChainError::Stopped {
                            error: refused,
                            attempts: std::mem::take(&mut self.attempts),
                        });
                    }
                },
            };
            for pick in unit.credentials(self.jitter) {
                if self.without == Some(pick.id) {
                    continue;
                }
                match self.next(pick, window, &call) {
                    Next::Call => {}
                    Next::Skip => continue,
                    Next::LeaveStep => return Ok(None),
                }
                if let Some(routed) = self.attempt(pick, window, call.as_ref()).await? {
                    return Ok(Some(routed));
                }
            }
        }
        Ok(None)
    }

    /// What to do with `pick`, the next target of a step with the time
    /// `window`. A target that is cooling down is remembered as skipped,
    /// with the `call` that would have been sent to it.
    fn next(&mut self, pick: Pick<'a, P>, window: Window, call: &Ready<'a, P, T>) -> Next {
        // The step's time never ends after the chain's, so this also holds
        // once the chain's deadline has passed.
        if self.now >= window.end {
            return Next::LeaveStep;
        }
        match self.chain.health.state(pick.id, self.now) {
            State::Available => Next::Call,
            state @ State::CoolingDown { until, .. } => {
                self.skipped.push(Skipped {
                    pick,
                    call: Arc::clone(call),
                    until,
                    state,
                });
                Next::Skip
            }
        }
    }

    /// Sends `call` to one target with its retries, or in pieces.
    /// `Ok(Some(_))` is the answer, `Ok(None)` means the chain moves on, and
    /// the error is the end of the request because the fallback rule said to
    /// stop.
    async fn attempt(
        &mut self,
        pick: Pick<'a, P>,
        window: Window,
        call: &dyn Call<P, T>,
    ) -> Result<Option<Routed<T>>, ChainError> {
        let first = self.attempts.len();
        let result = match call.pieces(&pick.written.limits, &self.chain.settings.chunking) {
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

    /// What is sent to the written target of `unit`, or its refusal by its
    /// limits, if the request is over one. Limits and voices belong to the
    /// written target, not to a key, so it is checked, and its voice found,
    /// once, before its keys are ordered. A refusal is in the trace as one
    /// attempt that took no time, under the written target with its first
    /// credential. It is not a call: health and the selectors do not hear of
    /// it, and the retry policy is not asked.
    fn ready(&mut self, unit: &Unit<'a, P>) -> Result<Ready<'a, P, T>, ProviderError> {
        let chain = self.chain;
        self.request
            .for_target(unit.written, &chain.settings)
            .inspect_err(|refused| {
                self.attempts.push(Attempt::failed(
                    unit.key.clone(),
                    refused.clone(),
                    Duration::ZERO,
                ));
                if self.refused.is_none() {
                    self.refused = Some(refused.clone());
                }
            })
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

/// Tells the selectors that the target of `pick` answered in `latency`, a time of `timing`.
fn answered<P>(pick: Pick<'_, P>, timing: Timing, latency: Duration) {
    pick.step.selectors.of(timing).record(pick.key, latency);
    pick.written.selectors.of(timing).record(pick.id, latency);
}

/// The failure the retry policy, the fallback rule and the trace get for a
/// call that was cut because the time of its step or of the chain was over.
fn cut_by_the_deadline() -> ProviderError {
    ProviderError::new(
        ErrorKind::Timeout,
        "the call did not finish before the deadline",
    )
}
