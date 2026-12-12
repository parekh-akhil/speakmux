//! The random part of a wait: the fixed source that tests use, and the range
//! of the real one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::routing::time::{FixedJitter, Jitter, RandomJitter};

#[test]
fn a_fixed_jitter_always_gives_its_value() {
    let jitter = FixedJitter(0.25);

    assert_eq!(jitter.fraction(), 0.25);
    assert_eq!(jitter.fraction(), 0.25);
    assert_eq!(FixedJitter(1.0).fraction(), 1.0);
}

#[test]
fn a_random_jitter_stays_from_zero_to_one_and_varies() {
    let jitter = RandomJitter;

    let drawn: Vec<f64> = (0..256).map(|_| jitter.fraction()).collect();

    assert!(
        drawn.iter().all(|value| (0.0..1.0).contains(value)),
        "{drawn:?}"
    );
    assert!(drawn.iter().any(|value| *value != drawn[0]), "{drawn:?}");
}

#[test]
fn a_jitter_can_be_shared_between_threads_behind_the_trait() {
    fn shared<T: Send + Sync>(_: &T) {}
    let boxed: Box<dyn Jitter> = Box::new(RandomJitter);

    shared(&boxed);
    shared(&FixedJitter(0.5));
}
