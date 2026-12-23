//! The targets of one step in the order a request tries them.

use super::chain::{Step, Written};
use super::select::Timing;
use super::target::TargetId;
use super::time::Jitter;

/// One written target of a step, at its place in the order of a request.
pub(super) struct Unit<'a, P> {
    step: &'a Step<P>,
    timing: Timing,
    /// The name of the written target for the step's selector: the written
    /// target with its first credential.
    pub(super) key: &'a TargetId,
    pub(super) written: &'a Written<P>,
}

/// One target of a step, with what the engine needs to call it and to
/// record how the call went.
pub(super) struct Pick<'a, P> {
    pub(super) step: &'a Step<P>,
    /// The name of the written target for the step's selector.
    pub(super) key: &'a TargetId,
    pub(super) written: &'a Written<P>,
    pub(super) id: &'a TargetId,
    pub(super) provider: &'a P,
}

impl<P> Clone for Pick<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for Pick<'_, P> {}

/// The written targets of `step` in the order of the step's selector for
/// calls of `timing`. Their
/// credentials are not ordered yet: that is done for one written target at
/// a time, when a request gets to it ([`Unit::credentials`]).
pub(super) fn written<'a, P>(
    step: &'a Step<P>,
    timing: Timing,
    jitter: &dyn Jitter,
) -> Vec<Unit<'a, P>> {
    let places = step.selectors.of(timing).order(&step.keys, jitter);
    let unit = |place: usize| {
        Some(Unit {
            step,
            timing,
            key: step.keys.get(place)?,
            written: step.written.get(place)?,
        })
    };
    places.into_iter().filter_map(unit).collect()
}

impl<'a, P> Unit<'a, P> {
    /// The targets the written target stands for, in the order of the
    /// provider's selector. Each call is one order of that selector: a
    /// round robin among the credentials moves one place on.
    pub(super) fn credentials(&self, jitter: &dyn Jitter) -> Vec<Pick<'a, P>> {
        let places = self
            .written
            .selectors
            .of(self.timing)
            .order(&self.written.ids, jitter);
        let pick = |place: usize| {
            Some(Pick {
                step: self.step,
                key: self.key,
                written: self.written,
                id: self.written.ids.get(place)?,
                provider: self.written.providers.get(place)?,
            })
        };
        places.into_iter().filter_map(pick).collect()
    }
}
