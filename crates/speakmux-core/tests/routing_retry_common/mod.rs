//! Helpers shared by the tests of the retry policy.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use speakmux_core::config::RetryConfig;
use speakmux_core::routing::retry::RetryPolicy;
use speakmux_core::routing::time::{FixedJitter, Jitter};
use speakmux_core::speech::{ErrorKind, ProviderError};

/// The whole of the computed wait.
pub const FULL: FixedJitter = FixedJitter(1.0);

/// More time than any wait of these tests.
pub const PLENTY: Duration = Duration::from_hours(48);

/// A jitter that counts how often it is asked.
pub struct Counting {
    asked: AtomicU32,
}

impl Counting {
    pub fn new() -> Self {
        Self {
            asked: AtomicU32::new(0),
        }
    }

    pub fn asked(&self) -> u32 {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Jitter for Counting {
    fn fraction(&self) -> f64 {
        self.asked.fetch_add(1, Ordering::SeqCst);
        1.0
    }
}

/// A policy with waits of 100 ms doubling up to 1 s, and `max_attempts`
/// calls for one target.
pub fn policy(max_attempts: u32) -> RetryPolicy {
    RetryPolicy::new(&config(max_attempts))
}

pub fn config(max_attempts: u32) -> RetryConfig {
    RetryConfig {
        enabled: true,
        max_attempts,
        base_delay_ms: 100,
        max_delay_ms: 1_000,
        honor_retry_after: true,
    }
}

pub fn error(kind: ErrorKind) -> ProviderError {
    ProviderError::new(kind, "upstream said no")
}

pub fn timeout() -> ProviderError {
    error(ErrorKind::Timeout)
}

pub fn millis(value: u64) -> Option<Duration> {
    Some(Duration::from_millis(value))
}
