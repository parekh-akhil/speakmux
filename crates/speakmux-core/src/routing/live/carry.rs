//! A live session over as many sessions of providers as it takes.
//!
//! Once a session breaks, or is close to the longest its provider allows,
//! the request goes through the chain again, and the session that opens is
//! first sent the audio whose words are not complete.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::mpsc;

use super::kept::Step;
use super::leg::{Leg, Memory, Shared, Turn};
use super::stays::Stays;
use super::{Open, SESSION_OVER, Told};
use crate::routing::chain::{Chain, Steps};
use crate::routing::engine::Run;
use crate::routing::target::TargetId;
use crate::routing::time::Jitter;
use crate::routing::trace::{Attempt, ChainError, Routed};
use crate::speech::{ErrorKind, LiveRequest, LiveSession, ProviderError, Turns};

/// How many sessions in a row may break without completing a phrase. After
/// the last of them the client's session is over.
const BREAKS: usize = 3;

/// The most audio that is taken while no session is open, in seconds. Past
/// it the client waits.
const HELD: Duration = Duration::from_secs(30);

/// The silence that ends a phrase, for a provider that was not told one.
const SILENCE: Duration = Duration::from_millis(500);

pub(super) struct Carry<'c> {
    chain: &'c Chain,
    jitter: &'c dyn Jitter,
    /// What every session after the first is asked for.
    request: LiveRequest,
    steps: mpsc::Receiver<Step>,
    shared: Shared,
}

impl<'c> Carry<'c> {
    /// Goes on from the first session of `request`, which `finds_pauses` or
    /// not.
    pub(super) fn of(
        chain: &'c Chain,
        jitter: &'c dyn Jitter,
        mut request: LiveRequest,
        finds_pauses: bool,
        steps: mpsc::Receiver<Step>,
        words: mpsc::Sender<Told>,
        stays: Arc<Stays>,
    ) -> Self {
        let mut silence = SILENCE;
        // Who ends phrases is settled now: the client was told.
        request.turns = match request.turns {
            Turns::Detected { silence_ms, .. } if finds_pauses => {
                if let Some(millis) = silence_ms {
                    silence = Duration::from_millis(u64::from(millis));
                }
                Turns::Detected {
                    silence_ms,
                    optional: false,
                }
            }
            _ => Turns::Committed,
        };
        let rate = request.sample_rate;
        Self {
            chain,
            jitter,
            steps,
            shared: Shared {
                memory: Mutex::new(Memory::at(rate)),
                words,
                stays,
                idle: chain.settings.streaming.idle_timeout(),
                silence,
                rate,
            },
            request,
        }
    }

    /// Transcribes until all is said, from the session that is open with
    /// `target`. The error is that of the last session that broke, when no
    /// other goes on.
    pub(super) async fn run(
        mut self,
        mut target: TargetId,
        session: LiveSession,
    ) -> Result<(), ProviderError> {
        let mut leg = self.leg(&target, session);
        let mut breaks = 0;
        loop {
            let (turn, phrases) = leg.run(&self.shared, &mut self.steps).await;
            if phrases {
                breaks = 0;
            }
            let broke = match turn {
                Turn::Over => return Ok(()),
                Turn::Due => None,
                Turn::Broke(error) => {
                    breaks += 1;
                    if breaks == BREAKS || self.shared.memory().kept.is_finished() {
                        return Err(error);
                    }
                    Some(error)
                }
            };
            self.carry();
            let next = match self.next(&target, broke.as_ref(), breaks).await {
                Ok(next) => next,
                Err(failed) => {
                    self.shared.stays.ended(failed.attempts());
                    return Err(broke.unwrap_or_else(|| why(&failed)));
                }
            };
            let stays = &self.shared.stays;
            if let Some(stay) = stays.opened(&next.target, next.attempts, broke.is_some()) {
                // Nobody hears it once the client is gone.
                let _ = self.shared.words.send(Told::Moved(stay)).await;
            }
            leg = self.leg(&next.target, next.value);
            target = next.target;
        }
    }

    fn leg(&self, target: &TargetId, session: LiveSession) -> Leg {
        Leg::of(target.clone(), Arc::clone(&self.chain.health), session)
    }

    /// Gets what is not settled ready for another session.
    fn carry(&self) {
        let mut memory = self.shared.memory();
        if memory.is_calm() {
            memory.kept.only_the_end();
        }
        let start = memory.kept.start();
        let began = memory.kept.seconds(start);
        memory.phrasing.carry(start, began);
    }

    /// Opens a session after that with `target`, which broke with `broke`
    /// unless it was only due. A target that stopped answering, or broke
    /// twice, is asked again only when there is no other.
    async fn next(
        &mut self,
        target: &TargetId,
        broke: Option<&ProviderError>,
        breaks: usize,
    ) -> Result<Routed<LiveSession>, ChainError> {
        let silent = broke.is_some_and(|error| error.kind() == ErrorKind::Timeout);
        if !silent && breaks < 2 {
            return self.open(None).await;
        }
        match self.open(Some(target)).await {
            // Nobody else was asked, so nobody else is there.
            Err(error) if error.attempts().is_empty() => self.open(None).await,
            opened => opened,
        }
    }

    /// Sends the request through the chain, `without` a target. What the
    /// client says meanwhile is kept.
    async fn open(
        &mut self,
        without: Option<&TargetId>,
    ) -> Result<Routed<LiveSession>, ChainError> {
        let Steps::Stt(steps) = &self.chain.steps else {
            return Err(self.chain.wrong_kind(crate::config::ChainKind::Stt));
        };
        let request = Open(self.request.clone());
        let opening = Run::new(self.chain, self.jitter, &request)
            .without(without)
            .through(steps);
        let mut opening = std::pin::pin!(opening);
        let room = {
            let kept = &self.shared.memory().kept;
            kept.held() + kept.bytes(HELD)
        };
        let mut speaking = true;
        loop {
            let has_room = speaking && self.shared.memory().kept.held() < room;
            tokio::select! {
                biased;
                opened = &mut opening => return opened,
                step = self.steps.recv(), if has_room => match step {
                    Some(step) => self.shared.memory().kept.push(&step),
                    None => speaking = false,
                },
            }
        }
    }
}

/// Why no session followed one that was due.
fn why(failed: &ChainError) -> ProviderError {
    let last = failed.attempts().iter().rev().find_map(Attempt::error);
    last.cloned()
        .unwrap_or_else(|| ProviderError::new(ErrorKind::Upstream, SESSION_OVER))
}
