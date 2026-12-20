//! What the health tracker remembers: the cooldown of each key, and the
//! failures in a row and the cooldown of each target.

use std::collections::HashMap;
use std::time::Duration;

use tokio::time::Instant;

use super::Cause;
use crate::routing::target::TargetId;

/// One cooldown: the time from `began` to `until`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cooldown {
    /// When it started. A call that began no later than this was under way
    /// when the cooldown started.
    pub(super) began: Instant,
    /// When it ends.
    pub(super) until: Instant,
    /// Why the target is set aside.
    pub(super) cause: Cause,
}

impl Cooldown {
    /// Whether the cooldown is still running at `now`.
    pub(super) fn runs(self, now: Instant) -> bool {
        self.until > now
    }

    /// Whether a failure at `now` of a call that began at `started` says
    /// nothing new to the record this cooldown belongs to: the cooldown is
    /// running, or the call began no later than the cooldown did.
    pub(super) fn covers(self, started: Instant, now: Instant) -> bool {
        self.runs(now) || started <= self.began
    }

    /// Whether the cooldown is running at `now` and began no earlier than
    /// the call that began at `started`: the call was under way when the
    /// cooldown started, and its answer does not end it.
    pub(super) fn outlasts(self, started: Instant, now: Instant) -> bool {
        self.runs(now) && started <= self.began
    }

    /// This cooldown of a key, still running, joined with one of `cause`
    /// that would end at `until`. The later end stays. The cause is a
    /// rejected key when either is one, and otherwise the cause of the one
    /// that ends later; on a tie the running one.
    fn joined(self, until: Instant, cause: Cause) -> Self {
        let cause = if self.cause == Cause::Auth || cause == Cause::Auth {
            Cause::Auth
        } else if until > self.until {
            cause
        } else {
            self.cause
        };
        Self {
            began: self.began,
            until: self.until.max(until),
            cause,
        }
    }

    /// The cooldown of a key and the one of a target that uses the key, as
    /// one cooldown of that target. Two that overlap count as one, from the
    /// start of the first to the end of the last: its cause is a rejected
    /// key when the key's is, and otherwise the cause of the one that ends
    /// later; on a tie the target's own, which began first. Of two that do
    /// not overlap, the later one is the target's last cooldown.
    fn of_key_and_target(key: Self, own: Self) -> Self {
        if key.began >= own.until {
            return key;
        }
        if own.began >= key.until {
            return own;
        }
        let cause = if key.cause == Cause::Auth || key.until > own.until {
            key.cause
        } else {
            own.cause
        };
        Self {
            began: key.began.min(own.began),
            until: key.until.max(own.until),
            cause,
        }
    }
}

/// What the tracker remembers about one target.
#[derive(Debug, Default, Clone, Copy)]
struct Count {
    /// Counted failures since the last success.
    failures: u32,
    /// Failure cooldowns started since the last success. Each one doubles the
    /// next.
    repeats: u32,
    /// The last failure cooldown since the last success. It may have ended
    /// already.
    cooldown: Option<Cooldown>,
}

/// Everything the tracker remembers.
#[derive(Debug, Default)]
pub(super) struct Records {
    /// The last quota or auth cooldown of each key since its last success:
    /// by provider entry, then by the place of the credential in the
    /// entry's list. It may have ended already.
    keys: HashMap<String, HashMap<usize, Cooldown>>,
    /// The failures in a row of each target, and its failure cooldown.
    targets: HashMap<TargetId, Count>,
}

impl Records {
    /// The last quota or auth cooldown of the key of `target`. It may have
    /// ended already.
    pub(super) fn of_key(&self, target: &TargetId) -> Option<Cooldown> {
        self.keys
            .get(&target.provider)
            .and_then(|keys| keys.get(&target.credential))
            .copied()
    }

    /// The last failure cooldown of `target` itself. It may have ended
    /// already.
    pub(super) fn own(&self, target: &TargetId) -> Option<Cooldown> {
        self.targets.get(target).and_then(|count| count.cooldown)
    }

    /// The last cooldown that sets `target` aside, of its key or of its
    /// own, whichever applies (see [`Cooldown::of_key_and_target`]). It may
    /// have ended already.
    pub(super) fn last(&self, target: &TargetId) -> Option<Cooldown> {
        match (self.of_key(target), self.own(target)) {
            (Some(key), Some(own)) => Some(Cooldown::of_key_and_target(key, own)),
            (one, other) => one.or(other),
        }
    }

    /// Sets the key of `target` aside at `now` for `length` because of
    /// `cause`, or joins that with the cooldown of the key that is running.
    /// A cooldown that would not end after `now` is none and is not kept.
    pub(super) fn set_key_aside(
        &mut self,
        target: &TargetId,
        now: Instant,
        length: Duration,
        cause: Cause,
    ) {
        let until = after(now, length);
        if until <= now {
            return;
        }
        let keys = self.keys.entry(target.provider.clone()).or_default();
        let running = keys
            .get(&target.credential)
            .filter(|cooldown| cooldown.runs(now));
        let cooldown = match running {
            Some(running) => running.joined(until, cause),
            None => Cooldown {
                began: now,
                until,
                cause,
            },
        };
        keys.insert(target.credential, cooldown);
    }

    /// Counts one failure of `target` at `now`. When the count has reached
    /// `threshold`, a failure cooldown starts: `first` long, doubled for
    /// each one since the last success, and at most `longest`. One that
    /// would not end after `now` is none and is not kept.
    pub(super) fn count(
        &mut self,
        target: &TargetId,
        now: Instant,
        threshold: u32,
        first: Duration,
        longest: Duration,
    ) {
        let count = self.targets.entry(target.clone()).or_default();
        count.failures = count.failures.saturating_add(1);
        if count.failures < threshold {
            return;
        }
        let length = 1_u32
            .checked_shl(count.repeats)
            .map_or(Duration::MAX, |factor| first.saturating_mul(factor))
            .min(longest);
        let until = after(now, length);
        if until <= now {
            return;
        }
        count.repeats = count.repeats.saturating_add(1);
        count.cooldown = Some(Cooldown {
            began: now,
            until,
            cause: Cause::Failures,
        });
    }

    /// Forgets what is kept for `target` itself: its failures in a row, the
    /// doubling and its failure cooldown.
    pub(super) fn forget_own(&mut self, target: &TargetId) {
        self.targets.remove(target);
    }

    /// Forgets the cooldown of the key of `target`.
    pub(super) fn forget_key(&mut self, target: &TargetId) {
        if let Some(keys) = self.keys.get_mut(&target.provider) {
            keys.remove(&target.credential);
            if keys.is_empty() {
                self.keys.remove(&target.provider);
            }
        }
    }

    /// How many records are held: one for each key, and one for each target.
    /// The records of the keys and targets that `key` finds again: it
    /// gives the place in its entry's list a key of an entry has now, or
    /// `None` for a key that is gone or changed. Every other record is
    /// left out.
    pub(super) fn carried(&self, key: &dyn Fn(&str, usize) -> Option<usize>) -> Self {
        let keys = self
            .keys
            .iter()
            .map(|(provider, places)| {
                let places = places
                    .iter()
                    .filter_map(|(place, cooldown)| Some((key(provider, *place)?, *cooldown)))
                    .collect();
                (provider.clone(), places)
            })
            .filter(|(_, places): &(String, HashMap<usize, Cooldown>)| !places.is_empty())
            .collect();
        let targets = self
            .targets
            .iter()
            .filter_map(|(target, count)| {
                let credential = key(&target.provider, target.credential)?;
                let moved = TargetId {
                    credential,
                    ..target.clone()
                };
                Some((moved, *count))
            })
            .collect();
        Self { keys, targets }
    }

    pub(super) fn len(&self) -> usize {
        let keys: usize = self.keys.values().map(HashMap::len).sum();
        keys + self.targets.len()
    }
}

/// The time `wait` after `now`. A time too far ahead for the clock to hold
/// becomes the farthest one found by halving the wait.
fn after(now: Instant, wait: Duration) -> Instant {
    std::iter::successors(Some(wait), |wait| Some(*wait / 2))
        .find_map(|wait| now.checked_add(wait))
        .unwrap_or(now)
}
