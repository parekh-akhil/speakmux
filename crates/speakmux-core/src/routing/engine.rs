//! The chain engine: one request through the steps and targets of a
//! [`Chain`].
//!
//! The engine holds no rule of its own. It asks the four parts and does what
//! they say:
//!
//! - the selectors give the order of the targets of a step, and hear of
//!   every outcome;
//! - the health tracker says which target to skip, and hears of every
//!   outcome with the time its call began;
//! - the retry policy says whether the target that failed is called again,
//!   and after what wait;
//! - the fallback rule says whether the chain moves on or stops.
//!
//! What the engine adds is time: each call is bounded by the deadline of its
//! step and of the chain, and no call starts once either has passed. A part
//! that is switched off answers as if it were not there, so the engine has
//! no case for it.
//!
//! # One request
//!
//! For each step in order, the targets of the step are ordered (see
//! [`Chain`]) and tried one after the other:
//!
//! 1. A target that is cooling down is skipped. That is no call, takes no
//!    time and leaves nothing in the trace.
//! 2. The target is called. The call is cut when the step's time is over;
//!    a call that was cut counts as a failure of kind `Timeout`.
//! 3. On an answer, the request is done.
//! 4. On a failure the retry policy is asked. If it gives a wait, the engine
//!    waits and calls the same target again, whether or not the failure
//!    started a cooldown for it. A wait always ends before the step's time
//!    does.
//! 5. Otherwise the fallback rule is asked. `Stop` ends the request with
//!    [`ChainError::Stopped`]; `MoveOn` goes to the next target, and after
//!    the last target of a step to the next step.
//!
//! A step's time starts when the step starts, and is the step's deadline or
//! what is left of the chain's, whichever is shorter. When it is over the
//! chain goes to the next step. When the chain's deadline has passed the
//! request ends with [`ChainError::Deadline`]; when the targets are used up
//! before that, with [`ChainError::Exhausted`].
//!
//! # When every target is cooling down
//!
//! If every target of every step was skipped and no call was made, the chain
//! does not fail at once. It calls one target after all: the one whose
//! cooldown ends soonest among those that are not set aside for a rejected
//! key, with the usual retries and the usual end. If that call answers, the
//! health tracker ends the target's cooldown. If only rejected keys are
//! left, the request ends with [`ChainError::Exhausted`] and no attempt.

use std::time::Duration;

use tokio::time::Instant;

use super::call::{Call, Synthesize, Transcribe};
use super::chain::{Chain, Step, Steps};
use super::fallback::Outcome;
use super::health::{Cause, State};
use super::pick::{Pick, order};
use super::time::Jitter;
use super::trace::{Attempt, ChainError, Routed};
use crate::config::ChainKind;
use crate::speech::{ErrorKind, ProviderError, Speech, SttRequest, Transcript, TtsRequest};

impl Chain {
    /// Transcribes one clip with the first target of the chain that
    /// answers. The `model` of `request` is replaced by the model of each
    /// target that is called. `jitter` gives the random part of retry waits
    /// and of the `latency` strategy.
    ///
    /// The time is read from the tokio clock, and waits are tokio sleeps, so
    /// the call must run inside a tokio runtime with time enabled.
    ///
    /// # Errors
    ///
    /// Returns [`ChainError::Stopped`] when a target failed and the fallback
    /// rule did not allow another to be tried, [`ChainError::Exhausted`]
    /// when every target that could be tried failed,
    /// [`ChainError::Deadline`] when the chain's deadline passed first, and
    /// [`ChainError::WrongKind`] when the chain is a text-to-speech chain.
    pub async fn transcribe(
        &self,
        request: SttRequest,
        jitter: &dyn Jitter,
    ) -> Result<Routed<Transcript>, ChainError> {
        let Steps::Stt(steps) = &self.steps else {
            return Err(self.wrong_kind(ChainKind::Stt));
        };
        Run::new(self, jitter, &Transcribe(request))
            .through(steps)
            .await
    }

    /// Synthesizes speech with the first target of the chain that answers.
    /// The `model` of `request` is replaced by the model of each target
    /// that is called. `jitter` gives the random part of retry waits and of
    /// the `latency` strategy.
    ///
    /// The time is read from the tokio clock, and waits are tokio sleeps, so
    /// the call must run inside a tokio runtime with time enabled.
    ///
    /// # Errors
    ///
    /// Returns [`ChainError::Stopped`] when a target failed and the fallback
    /// rule did not allow another to be tried, [`ChainError::Exhausted`]
    /// when every target that could be tried failed,
    /// [`ChainError::Deadline`] when the chain's deadline passed first, and
    /// [`ChainError::WrongKind`] when the chain is a speech-to-text chain.
    pub async fn synthesize(
        &self,
        request: TtsRequest,
        jitter: &dyn Jitter,
    ) -> Result<Routed<Speech>, ChainError> {
        let Steps::Tts(steps) = &self.steps else {
            return Err(self.wrong_kind(ChainKind::Tts));
        };
        Run::new(self, jitter, &Synthesize(request))
            .through(steps)
            .await
    }

    fn wrong_kind(&self, asked: ChainKind) -> ChainError {
        ChainError::WrongKind {
            chain: self.kind(),
            asked,
        }
    }
}

/// A target that was skipped because it is cooling down.
struct Skipped<'a, P> {
    pick: Pick<'a, P>,
    until: Instant,
    cause: Cause,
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

/// One request on its way through a chain.
struct Run<'a, P, T> {
    chain: &'a Chain,
    jitter: &'a dyn Jitter,
    call: &'a dyn Call<P, T>,
    /// The chain's deadline for this request.
    end: Instant,
    attempts: Vec<Attempt>,
    skipped: Vec<Skipped<'a, P>>,
}

impl<'a, P, T> Run<'a, P, T> {
    fn new(chain: &'a Chain, jitter: &'a dyn Jitter, call: &'a dyn Call<P, T>) -> Self {
        Self {
            chain,
            jitter,
            call,
            end: Instant::now() + chain.deadline,
            attempts: Vec::new(),
            skipped: Vec::new(),
        }
    }

    /// Takes the request through `steps` in order.
    async fn through(mut self, steps: &'a [Step<P>]) -> Result<Routed<T>, ChainError> {
        for step in steps {
            // A step that cannot start in time is not even ordered, so its
            // round robin stays where it is.
            if Instant::now() >= self.end {
                break;
            }
            let step_end = self.step_end(step);
            for pick in order(step, self.jitter) {
                match self.next(pick, step_end) {
                    Next::Call => {}
                    Next::Skip => continue,
                    Next::LeaveStep => break,
                }
                if let Some(routed) = self.attempt(pick, step_end).await? {
                    return Ok(routed);
                }
            }
        }
        self.after_the_last_step().await
    }

    /// When the time of `step` is over, if the step starts now.
    fn step_end(&self, step: &Step<P>) -> Instant {
        (Instant::now() + step.deadline).min(self.end)
    }

    /// What to do with `pick`, the next target of a step whose time ends at
    /// `step_end`. A target that is cooling down is remembered as skipped.
    fn next(&mut self, pick: Pick<'a, P>, step_end: Instant) -> Next {
        let now = Instant::now();
        // The step's time never ends after the chain's, so this also holds
        // once the chain's deadline has passed.
        if now >= step_end {
            return Next::LeaveStep;
        }
        match self.chain.health.state(pick.id, now) {
            State::Available => Next::Call,
            State::CoolingDown { until, cause } => {
                self.skipped.push(Skipped { pick, until, cause });
                Next::Skip
            }
        }
    }

    /// Runs one target with its retries. `Ok(Some(_))` is the answer,
    /// `Ok(None)` means the chain moves on, and the error is the end of the
    /// request because the fallback rule said to stop.
    async fn attempt(
        &mut self,
        pick: Pick<'a, P>,
        step_end: Instant,
    ) -> Result<Option<Routed<T>>, ChainError> {
        match self.call_with_retries(pick, step_end).await {
            Ok(value) => Ok(Some(Routed {
                value,
                target: pick.id.clone(),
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

    /// Calls one target until it answers or the retry policy gives no
    /// further wait. The error is the one of the last call.
    async fn call_with_retries(
        &mut self,
        pick: Pick<'a, P>,
        step_end: Instant,
    ) -> Result<T, ProviderError> {
        let mut made = 0_u32;
        loop {
            let error = match self.call_once(pick, step_end).await {
                Ok(value) => return Ok(value),
                Err(error) => error,
            };
            made = made.saturating_add(1);
            let left = step_end.saturating_duration_since(Instant::now());
            match self.chain.retry.next_wait(made, &error, left, self.jitter) {
                // The policy gives only a wait that ends before `left` does.
                Some(wait) => tokio::time::sleep(wait).await,
                None => return Err(error),
            }
        }
    }

    /// Makes one call, cut at `step_end`, and records how it went.
    async fn call_once(
        &mut self,
        pick: Pick<'a, P>,
        step_end: Instant,
    ) -> Result<T, ProviderError> {
        let began = Instant::now();
        let budget = step_end.saturating_duration_since(began);
        let calling = self.call.call(pick.provider, &pick.id.model);
        let result = tokio::time::timeout(budget, calling)
            .await
            .unwrap_or_else(|_| Err(cut_by_the_deadline()));
        self.record(pick, result.as_ref().err(), began, budget);
        result
    }

    /// Records the outcome of a call that began at `began` and was allowed
    /// `budget`: `failure` is its error, `None` when it answered. Health and
    /// the selectors hear of both: the selectors get the latency of an
    /// answer, and of a failure the time it was allowed and whether it was
    /// the provider's fault.
    fn record(
        &mut self,
        pick: Pick<'a, P>,
        failure: Option<&ProviderError>,
        began: Instant,
        budget: Duration,
    ) {
        let now = Instant::now();
        let latency = now.saturating_duration_since(began);
        let outcome = match failure {
            None => {
                self.chain.health.record_success(pick.id);
                pick.step.selector.record(pick.key, latency);
                pick.written.selector.record(pick.id, latency);
                Ok(())
            }
            Some(error) => {
                self.chain.health.record_failure(pick.id, error, began, now);
                let fault = providers_fault(error);
                pick.step.selector.record_failure(pick.key, budget, fault);
                pick.written.selector.record_failure(pick.id, budget, fault);
                Err(error.code())
            }
        };
        self.attempts.push(Attempt {
            target: pick.id.clone(),
            outcome,
            latency,
        });
    }

    /// After the last step: if no call was made because every target is
    /// cooling down, one of them is tried after all; then the request is
    /// over.
    async fn after_the_last_step(mut self) -> Result<Routed<T>, ChainError> {
        if self.attempts.is_empty()
            && Instant::now() < self.end
            && let Some(pick) = self.soonest()
        {
            let step_end = self.step_end(pick.step);
            if let Some(routed) = self.attempt(pick, step_end).await? {
                return Ok(routed);
            }
        }
        Err(self.out())
    }

    /// Among the skipped targets that are not set aside for a rejected key,
    /// the one whose cooldown ends soonest; the earliest in the chain when
    /// two end together.
    fn soonest(&self) -> Option<Pick<'a, P>> {
        self.skipped
            .iter()
            .filter(|skipped| skipped.cause != Cause::Auth)
            .min_by_key(|skipped| skipped.until)
            .map(|skipped| skipped.pick)
    }

    /// The error of a request that got no answer and was not stopped.
    fn out(self) -> ChainError {
        if Instant::now() >= self.end {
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

/// The first HTTP status that says the provider's server failed, and not
/// that the request was refused.
const SERVER_FAILED: u16 = 500;

/// Whether `error` shows the target to be slow or broken, so that the
/// `latency` strategy counts the failed call as one that took all the time
/// it was allowed: a timeout, a connection that failed, or an error status
/// of the provider's server (or an error without a status). Every other
/// failure is about the request, the key or the account, and says nothing
/// of the target's speed.
fn providers_fault(error: &ProviderError) -> bool {
    // No arm for "any other kind": a kind that is added does not compile
    // until it is placed here.
    match error.kind() {
        ErrorKind::Timeout | ErrorKind::Transport => true,
        ErrorKind::Upstream => error.status().is_none_or(|status| status >= SERVER_FAILED),
        ErrorKind::Auth
        | ErrorKind::Quota
        | ErrorKind::UnsupportedCapability
        | ErrorKind::UnsupportedLanguage
        | ErrorKind::UnsupportedFormat
        | ErrorKind::InputTooLarge
        | ErrorKind::InvalidRequest
        | ErrorKind::InvalidResponse => false,
    }
}

/// The failure recorded for a call that was cut because the time of its
/// step or of the chain was over.
fn cut_by_the_deadline() -> ProviderError {
    ProviderError::new(
        ErrorKind::Timeout,
        "the call did not finish before the deadline",
    )
}
