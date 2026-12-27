//! How many password checks run and wait at one time.
//!
//! Argon2 takes about 19 MB and a good part of a processor for each hash, on
//! purpose. Without a bound, requests that arrive together would take that
//! much each. So at most [`RUNNING`] hashes run at a time, whether a password
//! is checked or a new one is set, and at most [`PLACES`] requests run or wait
//! for their turn. A request beyond that is refused at once, so the wait of
//! the others stays short.
//!
//! The place and the turn go with the work to its blocking thread. Argon2
//! cannot be stopped halfway, so a client that disconnects does not make room
//! before its hash has ended.
//!
//! Each turn keeps its memory for the next check. Freed and taken again on
//! whichever thread runs the work, it can stay with the allocator once for
//! each thread, which adds up to hundreds of MB on Linux.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::password::Memory;

/// The most hashes that run at one time.
pub const RUNNING: usize = 2;

/// The most requests that run a hash or wait for their turn.
pub const PLACES: usize = 16;

/// The seconds a request that finds no place is asked to wait.
pub const FULL_WAIT_SECONDS: u64 = 1;

/// The places, the turns and the memory of the turns.
pub struct Hashing {
    places: Arc<Semaphore>,
    turns: Arc<Semaphore>,
    /// The memory no turn uses now: at most one for each turn.
    spare: Arc<Mutex<Vec<Memory>>>,
}

/// One place, free again when dropped.
#[derive(Debug)]
pub struct Place {
    _permit: OwnedSemaphorePermit,
}

impl Default for Hashing {
    fn default() -> Self {
        Self {
            places: Arc::new(Semaphore::new(PLACES)),
            turns: Arc::new(Semaphore::new(RUNNING)),
            spare: Arc::default(),
        }
    }
}

impl Hashing {
    /// A place, or `None` when all are taken.
    pub fn place(&self) -> Option<Place> {
        let permit = Arc::clone(&self.places).try_acquire_owned().ok()?;
        Some(Place { _permit: permit })
    }

    /// Waits for a turn, runs `work` with the memory of the turn on a blocking
    /// thread and gives its result, or `None` when it did not finish.
    pub async fn run<T: Send + 'static>(
        &self,
        place: Place,
        work: impl FnOnce(&mut Memory) -> T + Send + 'static,
    ) -> Option<T> {
        let turn = Arc::clone(&self.turns).acquire_owned().await.ok()?;
        let spare = Arc::clone(&self.spare);
        tokio::task::spawn_blocking(move || {
            let mut memory = lock(&spare).pop().unwrap_or_default();
            let result = work(&mut memory);
            lock(&spare).push(memory);
            drop((turn, place));
            result
        })
        .await
        .ok()
    }
}

/// The lock of the spare memory. It is held for one push or pop, so a panic
/// of another holder left nothing half done.
fn lock(spare: &Mutex<Vec<Memory>>) -> MutexGuard<'_, Vec<Memory>> {
    spare.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn no_more_than_the_turns_run_at_once_and_the_rest_wait() {
        let hashing = Arc::new(Hashing::default());
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let mut tasks = Vec::new();
        while let Some(place) = hashing.place() {
            let (hashing, running, most) = (
                Arc::clone(&hashing),
                Arc::clone(&running),
                Arc::clone(&most),
            );
            tasks.push(tokio::spawn(async move {
                let work = move |_: &mut Memory| {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(5));
                    running.fetch_sub(1, Ordering::SeqCst);
                };
                hashing.run(place, work).await
            }));
        }
        assert_eq!(tasks.len(), PLACES, "one more than the places is refused");
        for task in tasks {
            assert_eq!(task.await.ok().flatten(), Some(()));
        }
        assert_eq!(most.load(Ordering::SeqCst), RUNNING);
        assert_eq!(hashing.places.available_permits(), PLACES);
        assert!(lock(&hashing.spare).len() <= RUNNING);
    }

    #[tokio::test]
    async fn a_dropped_request_keeps_its_turn_until_its_work_ends() {
        let hashing = Arc::new(Hashing::default());
        let (started, start) = tokio::sync::oneshot::channel();
        let (finish, finished) = mpsc::channel::<()>();
        let place = hashing.place();
        let task = tokio::spawn({
            let hashing = Arc::clone(&hashing);
            async move {
                let work = move |_: &mut Memory| {
                    let _ = started.send(());
                    let _ = finished.recv();
                };
                hashing.run(place?, work).await
            }
        });
        assert!(start.await.is_ok());

        task.abort();
        assert!(task.await.is_err_and(|error| error.is_cancelled()));

        assert_eq!(hashing.turns.available_permits(), RUNNING - 1);
        assert_eq!(hashing.places.available_permits(), PLACES - 1);
        assert!(finish.send(()).is_ok());
        let every_turn = u32::try_from(RUNNING).unwrap_or(u32::MAX);
        let freed = tokio::time::timeout(
            Duration::from_secs(10),
            hashing.turns.acquire_many(every_turn),
        );
        assert!(freed.await.is_ok(), "the turn is free after the work");
    }
}
