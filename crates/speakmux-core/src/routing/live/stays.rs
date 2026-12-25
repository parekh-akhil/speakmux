//! What is kept of a live session for the usage log: who heard it, and how
//! much each was sent.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

use crate::routing::target::TargetId;
use crate::routing::trace::Attempt;

/// The part of a live session that one target heard, over one session of
/// its provider or several in a row.
#[derive(Debug, Clone, PartialEq)]
pub struct Stay {
    /// Who heard it.
    pub target: TargetId,
    /// The attempts to open its sessions, and those of others before it.
    pub attempts: Vec<Attempt>,
    /// How long the audio it was sent plays. Audio that was sent twice
    /// counts twice, as it does for the provider.
    pub heard: Duration,
    /// The ids its provider gave the sessions.
    pub provider_requests: Vec<String>,
    /// How long it had the session.
    pub lasted: Duration,
    /// Whether it broke, so that another target went on.
    pub broke: bool,
}

/// The stays of a live session, in order.
#[derive(Debug)]
pub(super) struct Stays {
    /// The rate of the client's audio, in Hz.
    rate: u32,
    noted: Mutex<Vec<Noted>>,
}

#[derive(Debug)]
struct Noted {
    stay: Stay,
    began: Instant,
    bytes: u64,
    /// How many of the ids are of sessions that are over.
    over: usize,
}

impl Stays {
    pub(super) fn at(rate: u32) -> Self {
        Self {
            rate,
            noted: Mutex::default(),
        }
    }

    fn locked(&self) -> MutexGuard<'_, Vec<Noted>> {
        self.noted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `target` opened a session after `attempts`; the one before it is
    /// over, and broke if it `broke`. Gives the new stay, unless it is still
    /// the same target's.
    pub(super) fn opened(
        &self,
        target: &TargetId,
        attempts: Vec<Attempt>,
        broke: bool,
    ) -> Option<Stay> {
        let mut noted = self.locked();
        if let Some(last) = noted.last_mut() {
            if last.stay.target == *target {
                last.stay.attempts.extend(attempts);
                last.over = last.stay.provider_requests.len();
                return None;
            }
            last.stay.broke = broke;
            last.stay.lasted = last.began.elapsed();
        }
        let stay = Stay {
            target: target.clone(),
            attempts,
            heard: Duration::ZERO,
            provider_requests: Vec::new(),
            lasted: Duration::ZERO,
            broke: false,
        };
        noted.push(Noted {
            stay: stay.clone(),
            began: Instant::now(),
            bytes: 0,
            over: 0,
        });
        Some(stay)
    }

    /// No target went on after `attempts`.
    pub(super) fn ended(&self, attempts: &[Attempt]) {
        if let Some(last) = self.locked().last_mut() {
            last.stay.attempts.extend_from_slice(attempts);
        }
    }

    /// `bytes` of the client's audio were sent.
    pub(super) fn sent(&self, bytes: usize) {
        if let Some(last) = self.locked().last_mut() {
            let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
            last.bytes = last.bytes.saturating_add(bytes);
        }
    }

    /// The session that is open has these `ids`.
    pub(super) fn named(&self, ids: Vec<String>) {
        if let Some(last) = self.locked().last_mut() {
            last.stay.provider_requests.truncate(last.over);
            last.stay.provider_requests.extend(ids);
        }
    }

    pub(super) fn all(&self) -> Vec<Stay> {
        let stay = |noted: &Noted| Stay {
            heard: plays(noted.bytes, self.rate),
            ..noted.stay.clone()
        };
        let noted = self.locked();
        let mut all: Vec<Stay> = noted.iter().map(stay).collect();
        if let (Some(stay), Some(last)) = (all.last_mut(), noted.last()) {
            stay.lasted = last.began.elapsed();
        }
        all
    }
}

/// How long `bytes` of audio at `rate` Hz play.
pub(super) fn plays(bytes: u64, rate: u32) -> Duration {
    let samples = bytes / 2;
    let rate = u64::from(rate.max(1));
    Duration::from_secs(samples / rate)
        + Duration::from_nanos(samples % rate * 1_000_000_000 / rate)
}
