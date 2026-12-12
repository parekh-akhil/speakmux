//! The targets of one step in the order a request tries them.

use super::chain::{Step, Written};
use super::target::TargetId;
use super::time::Jitter;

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

/// The targets of `step` in the order to try them: the written targets in
/// the order of the step's selector, and for each one its credentials in
/// the order of the provider's selector.
pub(super) fn order<'a, P>(step: &'a Step<P>, jitter: &dyn Jitter) -> Vec<Pick<'a, P>> {
    let places = step.selector.order(&step.keys, jitter);
    let written = places
        .into_iter()
        .filter_map(|place| Some((step.keys.get(place)?, step.written.get(place)?)));
    written
        .flat_map(|(key, written)| {
            let credentials = written.selector.order(&written.ids, jitter);
            credentials.into_iter().filter_map(move |credential| {
                Some(Pick {
                    step,
                    key,
                    written,
                    id: written.ids.get(credential)?,
                    provider: written.providers.get(credential)?,
                })
            })
        })
        .collect()
}
