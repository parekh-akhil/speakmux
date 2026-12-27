//! How many live transcriptions are open. The count belongs to the running
//! server and not to one configuration, so it carries over a reload.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// The count of the open sessions. The clones share one.
#[derive(Debug, Clone, Default)]
pub(crate) struct Places(Arc<AtomicU32>);

/// The place of one session, given back when it is dropped.
#[derive(Debug)]
pub(crate) struct Place(Arc<AtomicU32>);

impl Places {
    /// A place, unless `most` are taken.
    pub(crate) fn take(&self, most: u32) -> Option<Place> {
        let taken = self.0.fetch_add(1, Ordering::AcqRel);
        // Dropped at once when there is no room, which gives it back.
        let place = Place(Arc::clone(&self.0));
        (taken < most).then_some(place)
    }

    /// How many are taken.
    pub(crate) fn open(&self) -> u32 {
        self.0.load(Ordering::Acquire)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_free_again_once_its_session_is_over() {
        let places = Places::default();
        let first = places.take(2).unwrap();
        let _second = places.clone().take(2).unwrap();
        assert!(places.take(2).is_none());
        assert!(places.take(1).is_none(), "a lower limit after a reload");
        assert!(places.take(3).is_some(), "a higher one, given back at once");

        drop(first);

        assert!(places.take(2).is_some());
    }
}
