//! The random source of the routing code, as an input.
//!
//! Routing uses a random value to spread waits, so that many callers do not
//! retry at the same moment. The value comes from a [`Jitter`] that the
//! caller passes in: [`RandomJitter`] when the gateway runs, and
//! [`FixedJitter`] in a test, where every wait must be known.

use std::hash::{BuildHasher, Hasher, RandomState};

/// A source of random fractions.
pub trait Jitter: Send + Sync {
    /// A value from 0 to 1. Each call gives a new one.
    fn fraction(&self) -> f64;
}

/// The [`Jitter`] the gateway runs with: a new value on every call, from 0
/// up to but not including 1, each as likely as any other.
///
/// The values spread waits and are good for nothing else: they come from
/// the randomly keyed hasher of the standard library and are not fit for
/// secrets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RandomJitter;

impl Jitter for RandomJitter {
    fn fraction(&self) -> f64 {
        // Every `RandomState` has keys of its own, so the hash of nothing
        // differs from one to the next. The top bits that an `f64` holds
        // exactly become a whole number below 2^53, and the division brings
        // it below 1.
        let bits = RandomState::new().build_hasher().finish();
        let kept = bits >> (u64::BITS - f64::MANTISSA_DIGITS);
        kept as f64 / (1_u64 << f64::MANTISSA_DIGITS) as f64
    }
}

/// A [`Jitter`] that always gives the same value. It is a test aid: with it
/// a wait or a choice that has a random part is the same on every run.
///
/// It is not for a running gateway, where equal waits would make callers
/// retry at the same moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedJitter(pub f64);

impl Jitter for FixedJitter {
    fn fraction(&self) -> f64 {
        self.0
    }
}
