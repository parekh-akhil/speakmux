//! Slowing down repeated failures of sign-in and setup, by address and
//! over all addresses.
//!
//! After [`FREE_FAILURES`] failures in a row from one address, that address
//! must wait before its next try: one second, doubling with each further
//! failure, up to [`MAX_WAIT_SECONDS`]. After [`MANY_FAILURES`] failures in
//! an hour from all addresses together, every try waits [`BUSY_WAIT_SECONDS`]
//! after the last failure. A success from an address forgets its failures.
//! The counts live in memory and start again with the gateway.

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

    /// Counts a failure of `address` at `now`.
    pub fn failed(&mut self, address: IpAddr, now: Instant) {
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

    /// Forgets the failures of `address` after a success.
    pub fn succeeded(&mut self, address: IpAddr) {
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
        limiter.succeeded(ONE);
        assert_eq!(limiter.wait(ONE, start), None);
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
