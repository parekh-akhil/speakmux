//! Helpers shared by the tests of the selector.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use speakmux_core::config::{LatencyConfig, Strategy};
use speakmux_core::routing::select::Selector;
use speakmux_core::routing::target::TargetId;
use speakmux_core::routing::time::{FixedJitter, Jitter};

/// A jitter value that never explores, whatever `explore_one_in` is.
pub const STAY: FixedJitter = FixedJitter(1.0);

/// Gives the values of a list in turn, starting again after the last, and
/// counts how often it was asked.
pub struct Script {
    values: Vec<f64>,
    asked: AtomicUsize,
}

impl Script {
    pub fn new(values: &[f64]) -> Self {
        Self {
            values: values.to_vec(),
            asked: AtomicUsize::new(0),
        }
    }

    pub fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Jitter for Script {
    fn fraction(&self) -> f64 {
        let turn = self.asked.fetch_add(1, Ordering::SeqCst);
        self.values[turn % self.values.len()]
    }
}

pub fn target(name: &str) -> TargetId {
    TargetId {
        provider: name.to_owned(),
        credential: 0,
        model: "model".to_owned(),
    }
}

pub fn targets(count: usize) -> Vec<TargetId> {
    (0..count)
        .map(|place| target(&format!("p{place}")))
        .collect()
}

pub fn latency_config() -> LatencyConfig {
    LatencyConfig {
        weight: 0.2,
        explore_one_in: 10,
    }
}

pub fn selector(strategy: Strategy) -> Selector {
    Selector::new(strategy, &latency_config())
}

pub fn millis(value: u64) -> Duration {
    Duration::from_millis(value)
}

pub fn is_permutation(order: &[usize], count: usize) -> bool {
    let mut sorted = order.to_vec();
    sorted.sort_unstable();
    sorted == (0..count).collect::<Vec<_>>()
}
