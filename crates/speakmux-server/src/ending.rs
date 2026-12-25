//! The end of an answer that goes on after its headers were sent: speech
//! that is sent on while it is made, and a live transcription. The log layer
//! waits for it before it writes the line and the row of the request.

use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::oneshot;

use crate::log::Line;

/// Adds what is known at the end to the line of the request.
pub(crate) type Complete = Box<dyn FnOnce(&mut Line) + Send>;

/// Where the log layer waits for the end of an answer. It is kept with the
/// answer, whose extensions must be `Clone`; the first to ask gets it.
#[derive(Clone)]
pub(crate) struct Ending(Arc<Mutex<Option<oneshot::Receiver<Complete>>>>);

impl Ending {
    /// An ending, and where to say that it has come.
    pub(crate) fn new() -> (oneshot::Sender<Complete>, Self) {
        let (over, waiting) = oneshot::channel();
        (over, Self(Arc::new(Mutex::new(Some(waiting)))))
    }

    /// Waits until the answer is over; `None` when nobody will say so.
    pub(crate) async fn over(self) -> Option<Complete> {
        let waiting = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        waiting.await.ok()
    }
}
