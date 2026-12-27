//! Slowing down repeated failures of sign-in and setup, by address and
//! over all addresses.
//!
//! After [`FREE_FAILURES`] failures in a row from one address, that address
//! must wait before its next try: one second, doubling with each further
//! failure, up to [`MAX_WAIT_SECONDS`]. After [`MANY_FAILURES`] failures in
//! an hour from all addresses together, every try waits [`BUSY_WAIT_SECONDS`]
//! after the last failure. A success from an address forgets its failures.
//! The counts live in memory and start again with the gateway.
//!
//! A password takes a moment to check, and tries that arrive together must
//! not all pass before the first of them has failed. So a sign-in counts as
//! a failure before its password is checked ([`Limiter::reserve`]), in the
//! same step that asks whether the address must wait, and a right password
//! takes the count back ([`Limiter::succeeded`]). A client that disconnects
//! during the check stays counted. The price is that of many sign-ins sent
//! together from one address only the first [`FREE_FAILURES`] are checked,
//! right passwords included.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::Duration;

use tokio::time::Instant;

/// The failures in a row an address has before it must wait.
pub const FREE_FAILURES: u32 = 5;

/// The longest wait of one address, in seconds.
pub const MAX_WAIT_SECONDS: u64 = 60;

/// The failures in an hour, from all addresses, after which every try
/// waits.
pub const MANY_FAILURES: usize = 50;

/// The wait of every try while there are many failures, in seconds.
pub const BUSY_WAIT_SECONDS: u64 = 5;

/// The most addresses remembered; past it the oldest is forgotten, so that
/// many addresses cannot fill the memory.
const MAX_ADDRESSES: usize = 10_000;

/// One hour.
const HOUR: Duration = Duration::from_secs(3_600);

/// The failures of one address.
#[derive(Debug, Clone, Copy)]
struct Record {
    in_a_row: u32,
    last: Instant,
}

/// A try counted as a failure before its outcome is known. Give it to
/// [`Limiter::succeeded`] when it was right and to [`Limiter::wrong`] when it
/// was not; dropped, it stays a failure.
#[derive(Debug)]
pub struct Attempt {
    address: IpAddr,
    at: Instant,
}

/// The failures remembered.
#[derive(Debug, Default)]
pub struct Limiter {
    by_address: HashMap<IpAddr, Record>,
    recent: VecDeque<Instant>,
}

impl Limiter {
    /// The seconds `address` must still wait at `now` before a try, or
    /// `None` when it may try now.
    pub fn wait(&mut self, address: IpAddr, now: Instant) -> Option<u64> {
        self.forget_old(now);
        let own = self.by_address.get(&address).and_then(|record| {
            let over = record.in_a_row.checked_sub(FREE_FAILURES)?;
            let seconds = 1u64
                .checked_shl(over)
                .unwrap_or(MAX_WAIT_SECONDS)
                .min(MAX_WAIT_SECONDS);
            until(record.last + Duration::from_secs(seconds), now)
        });
        let busy = (self.recent.len() >= MANY_FAILURES)
            .then(|| self.recent.back().copied())
            .flatten()
            .and_then(|last| until(last + Duration::from_secs(BUSY_WAIT_SECONDS), now));
        own.max(busy)
    }

    /// Counts a try of `address` at `now` as a failure until
    /// [`succeeded`](Self::succeeded) says otherwise.
    ///
    /// # Errors
    ///
    /// Returns the seconds `address` must still wait, and counts nothing,
    /// when it may not try now.
    pub fn reserve(&mut self, address: IpAddr, now: Instant) -> Result<Attempt, u64> {
        if let Some(wait) = self.wait(address, now) {
            return Err(wait);
        }
        self.failed(address, now);
        Ok(Attempt { address, at: now })
    }

    /// Asks `right` whether the try of `address` at `now` is right, and
    /// counts a failure when it is not. For a check that takes no time, such
    /// as the setup code's.
    ///
    /// # Errors
    ///
    /// Returns the seconds `address` must still wait, without asking
    /// `right`, when it may not try now.
    pub fn check(
        &mut self,
        address: IpAddr,
        now: Instant,
        right: impl FnOnce() -> bool,
    ) -> Result<bool, u64> {
        if let Some(wait) = self.wait(address, now) {
            return Err(wait);
        }
        let right = right();
        if !right {
            self.failed(address, now);
        }
        Ok(right)
    }

    /// Counts a failure of `address` at `now`.
    fn failed(&mut self, address: IpAddr, now: Instant) {
        if self.by_address.len() >= MAX_ADDRESSES && !self.by_address.contains_key(&address) {
            let oldest = self
                .by_address
                .iter()
                .min_by_key(|(_, record)| record.last)
                .map(|(address, _)| *address);
            if let Some(oldest) = oldest {
                self.by_address.remove(&oldest);
            }
        }
        let record = self.by_address.entry(address).or_insert(Record {
            in_a_row: 0,
            last: now,
        });
        record.in_a_row = record.in_a_row.saturating_add(1);
        record.last = now;
        self.recent.push_back(now);
    }

    /// Takes back the count of `attempt`, which was right, and forgets the
    /// failures of its address.
    pub fn succeeded(&mut self, attempt: Attempt) {
        self.forget(attempt.address);
        if let Some(place) = self.recent.iter().rposition(|at| *at == attempt.at) {
            self.recent.remove(place);
        }
    }

    /// Starts the wait of the address of `attempt` at `now`, when its wrong
    /// password was found out. A check can take longer than the first waits,
    /// and they would be over before the answer.
    pub fn wrong(&mut self, attempt: &Attempt, now: Instant) {
        if let Some(record) = self.by_address.get_mut(&attempt.address) {
            record.last = record.last.max(now);
        }
    }

    /// Forgets the failures of `address`.
    pub fn forget(&mut self, address: IpAddr) {
        self.by_address.remove(&address);
    }

    /// Drops the failures older than an hour from the count of all
    /// addresses.
    fn forget_old(&mut self, now: Instant) {
        while self
            .recent
            .front()
            .is_some_and(|first| now.duration_since(*first) >= HOUR)
        {
            self.recent.pop_front();
        }
    }
}

/// The whole seconds from `now` to `end`, rounded up, or `None` when `end`
/// has come.
fn until(end: Instant, now: Instant) -> Option<u64> {
    let left = end
        .checked_duration_since(now)
        .filter(|left| !left.is_zero())?;
    Some(left.as_secs() + u64::from(left.subsec_nanos() > 0))
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    const ONE: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1));
    const TWO: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2));

    #[test]
    fn an_address_waits_after_five_failures_twice_as_long_each_time() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        for _ in 0..FREE_FAILURES {
            assert_eq!(limiter.wait(ONE, start), None);
            limiter.failed(ONE, start);
        }
        assert_eq!(limiter.wait(ONE, start), Some(1));
        limiter.failed(ONE, start);
        assert_eq!(limiter.wait(ONE, start), Some(2));
        assert_eq!(limiter.wait(ONE, start + Duration::from_secs(2)), None);
        assert_eq!(limiter.wait(TWO, start), None, "another address is free");
        for _ in 0..20 {
            limiter.failed(ONE, start);
        }
        assert_eq!(limiter.wait(ONE, start), Some(MAX_WAIT_SECONDS));
    }

    #[test]
    fn a_success_forgets_the_failures_of_its_address() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        for _ in 0..10 {
            limiter.failed(ONE, start);
        }
        limiter.forget(ONE);
        assert_eq!(limiter.wait(ONE, start), None);
    }

    #[test]
    fn tries_that_arrive_together_get_no_more_than_the_free_failures() {
        let mut limiter = Limiter::default();
        let start = Instant::now();

        let tries: Vec<_> = (0..60).map(|_| limiter.reserve(ONE, start)).collect();

        let free = usize::try_from(FREE_FAILURES).unwrap_or(0);
        assert!(tries[..free].iter().all(Result::is_ok));
        for refused in &tries[free..] {
            assert_eq!(refused.as_ref().err(), Some(&1), "a refusal is not counted");
        }
        assert_eq!(limiter.recent.len(), free);
        assert!(limiter.reserve(TWO, start).is_ok());
        assert!(
            limiter
                .reserve(ONE, start + Duration::from_secs(1))
                .is_ok_and(|_| limiter.wait(ONE, start + Duration::from_secs(1)) == Some(2)),
            "the wait goes on from there"
        );
    }

    #[test]
    fn a_right_password_leaves_no_count_behind() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        for second in 0..200 {
            let now = start + Duration::from_secs(second);
            let attempt = limiter.reserve(ONE, now);
            assert!(attempt.is_ok(), "sign-in {second} is let through");
            attempt
                .into_iter()
                .for_each(|right| limiter.succeeded(right));
        }
        assert!(limiter.recent.is_empty());
        assert!(limiter.by_address.is_empty());
    }

    #[test]
    fn a_right_password_takes_back_its_own_count_only() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        let later = start + Duration::from_secs(1);
        assert!(limiter.reserve(TWO, start).is_ok());
        let right = limiter.reserve(ONE, start);
        assert!(limiter.reserve(TWO, later).is_ok());

        right.into_iter().for_each(|right| limiter.succeeded(right));

        assert_eq!(limiter.recent, [start, later]);
        assert_eq!(
            limiter.by_address.get(&TWO).map(|record| record.in_a_row),
            Some(2)
        );
    }

    #[test]
    fn the_wait_starts_when_the_wrong_password_is_found_out() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        let mut last = None;
        for _ in 0..FREE_FAILURES {
            last = limiter.reserve(ONE, start).ok();
        }
        let slow = start + Duration::from_secs(3);
        assert_eq!(limiter.wait(ONE, slow), None);

        last.iter().for_each(|attempt| limiter.wrong(attempt, slow));

        assert_eq!(limiter.wait(ONE, slow), Some(1));
        assert_eq!(limiter.recent.len(), 5, "it is not counted again");
    }

    #[test]
    fn a_check_without_a_wait_counts_wrong_tries_only() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        for _ in 0..20 {
            assert_eq!(limiter.check(ONE, start, || true), Ok(true));
        }
        assert!(limiter.recent.is_empty());
        for _ in 0..FREE_FAILURES {
            assert_eq!(limiter.check(ONE, start, || false), Ok(false));
        }
        let mut asked = false;
        let refused = limiter.check(ONE, start, || {
            asked = true;
            true
        });
        assert_eq!(refused, Err(1));
        assert!(!asked, "a try that must wait learns nothing");
    }

    #[test]
    fn many_failures_from_all_addresses_slow_every_try_for_an_hour() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        for place in 0..MANY_FAILURES {
            let octet = u8::try_from(place % 250).unwrap_or(0);
            limiter.failed(IpAddr::V4(Ipv4Addr::new(10, 1, 0, octet)), start);
        }
        assert_eq!(limiter.wait(TWO, start), Some(BUSY_WAIT_SECONDS));
        assert_eq!(limiter.wait(TWO, start + Duration::from_secs(5)), None);
        assert_eq!(limiter.wait(TWO, start + HOUR), None);
        assert!(
            limiter.recent.is_empty(),
            "failures older than an hour are dropped"
        );
    }
}
