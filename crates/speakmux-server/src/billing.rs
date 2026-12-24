//! What providers billed: read from the provider itself, for each call of a
//! request whose provider gives its calls ids and reports their cost
//! (`deepgram`; decision record 0011).
//!
//! The usage log keeps such a request with its calls ([`Call`]): the id of
//! each, and the provider entry, place and reference of the key that made
//! it, never the key. Every [`EVERY`] the gateway reads the calls that are
//! due, at most [`MOST_PER_ROUND`] at a time, with the provider built for
//! the same key in the state that serves now, so that the key that made a
//! call is the one that asks. A call is read [`LOOKS_AFTER`] the end of its
//! request: once, then again while the provider has not recorded it, then
//! never. A key that may not read what was billed gives up at once, and the
//! key's note says so for the Services page. A key that is no longer at its
//! place in the entry gives up too, and so does a call that still waits when
//! `[billing]` is turned off: nothing is asked once the owner says no.
//!
//! A reading never slows a request: it runs apart from them, and each takes
//! at most [`LOOK_TIMEOUT`].

use std::sync::{Arc, RwLock};
use std::time::Duration;

use speakmux_core::config::Config;
use speakmux_core::speech::{BilledCost, ErrorKind, ProviderError, SttProvider, TtsProvider};
use speakmux_providers::registry;
use speakmux_store::StoreError;
use speakmux_store::usage::{Call, DueCall, Looked};

use crate::app::AppState;
use crate::models::unix_now;

/// How often the calls that are due are read.
pub const EVERY: Duration = Duration::from_secs(30);

/// When a call is read, in seconds after the end of its request: the first
/// time, and again each time the provider has not recorded its cost yet.
/// After the last, its cost is unknown.
pub const LOOKS_AFTER: [u64; 3] = [120, 600, 1_800];

/// The most calls read in one round.
pub const MOST_PER_ROUND: u32 = 50;

/// The longest one reading may take.
pub const LOOK_TIMEOUT: Duration = Duration::from_secs(20);

/// The longest id of a call that is kept: an id past it, or with a
/// character other than an ASCII letter, a digit or `-`, is not read.
pub const MAX_CALL_ID: usize = 128;

/// Why a round of reading stopped.
#[derive(Debug)]
pub enum BillsError {
    /// The store could not give or keep the calls.
    Store(StoreError),
    /// A task of the store stopped before it ended.
    Stopped,
}

impl From<StoreError> for BillsError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl std::fmt::Display for BillsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(error) => error.fmt(f),
            Self::Stopped => f.write_str("a task of the store stopped before it ended"),
        }
    }
}

impl std::error::Error for BillsError {}

/// What gives the state that serves now, while there is one.
pub(crate) type Current = Arc<dyn Fn() -> Option<AppState> + Send + Sync>;

/// Where the reading finds the state that serves now, once the server is
/// made ([`app`](crate::app)).
#[derive(Clone, Default)]
pub(crate) struct Serving(Arc<RwLock<Option<Current>>>);

impl Serving {
    /// Reads with the state `current` gives from now on.
    pub(crate) fn set(&self, current: Current) {
        if let Ok(mut held) = self.0.write() {
            *held = Some(current);
        }
    }

    /// The state that serves now, when there is one.
    pub(crate) fn state(&self) -> Option<AppState> {
        let current = self.0.read().ok()?.clone()?;
        current()
    }
}

/// When a call of a request that ended at `at` is read first.
#[must_use]
pub fn first_look(at: u64) -> u64 {
    at.saturating_add(LOOKS_AFTER[0])
}

/// Whether `id` may be kept and read as the id of a call: 1 to
/// [`MAX_CALL_ID`] ASCII letters, digits and `-`.
#[must_use]
pub fn is_call_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_CALL_ID
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Whether the gateway reads what a provider entry of `kind` billed: its
/// kind reports a bill per call ([`registry::bills_per_call`]) and
/// `[billing]` of `config` lets the gateway read it.
pub(crate) fn reads_bills(config: &Config, kind: &str) -> bool {
    registry::bills_per_call(kind)
        && match kind {
            "deepgram" => config.billing.deepgram,
            _ => true,
        }
}

/// Reads the calls that are due every [`EVERY`], with the state `serving`
/// gives, for as long as the server runs.
pub(crate) async fn run(serving: Serving) {
    let mut every = tokio::time::interval(EVERY);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        let Some(state) = serving.state() else {
            continue;
        };
        if let Err(error) = read_bills(&state, unix_now()).await {
            tracing::warn!("the usage log could not read what providers billed: {error}");
        }
    }
}

/// Reads up to [`MOST_PER_ROUND`] calls that are due at `now`, one after
/// another, and keeps what each reading found; gives how many were read.
/// What the background reading does every [`EVERY`]; a test calls it with a
/// later `now` to read at once.
///
/// # Errors
///
/// The error of the store when it cannot give or keep the calls.
#[doc(hidden)]
pub async fn read_bills(state: &AppState, now: u64) -> Result<usize, BillsError> {
    let Some(admin) = state.admin() else {
        return Ok(0);
    };
    let store = admin.store();
    let due = {
        let store = Arc::clone(&store);
        tokio::task::spawn_blocking(move || store.due_calls(now, MOST_PER_ROUND))
            .await
            .map_err(|_| BillsError::Stopped)??
    };
    let count = due.len();
    for call in due {
        let (looked, reads) = look(state, &call, now).await;
        let store = Arc::clone(&store);
        tokio::task::spawn_blocking(move || {
            store.call_looked(call.request_id, call.position, looked)?;
            match reads {
                Some(reads) => store.key_reads_billing(&call.call.reference, reads),
                None => Ok(()),
            }
        })
        .await
        .map_err(|_| BillsError::Stopped)??;
    }
    Ok(count)
}

/// What reading `due` at `now` found, and whether the key may read what was
/// billed, when the reading says.
async fn look(state: &AppState, due: &DueCall, now: u64) -> (Looked, Option<bool>) {
    let Some(asker) = asker(state, &due.call) else {
        return (Looked::Unknown, None);
    };
    match tokio::time::timeout(LOOK_TIMEOUT, asker.billed_cost(&due.call.call)).await {
        Ok(Some(Ok(BilledCost::Usd(usd)))) if usd.is_finite() && usd >= 0.0 => {
            (Looked::Billed(usd), Some(true))
        }
        Ok(Some(Ok(BilledCost::Pending | BilledCost::NotFound))) => (again(due, now), Some(true)),
        Ok(Some(Err(error))) if error.kind() == ErrorKind::Auth => (Looked::Unknown, Some(false)),
        Ok(None) => (Looked::Unknown, None),
        Ok(Some(Ok(BilledCost::Usd(_)) | Err(_))) | Err(_) => (again(due, now), None),
    }
}

/// The side of a provider that reads what was billed for a call.
enum Asker {
    Stt(Arc<dyn SttProvider>),
    Tts(Arc<dyn TtsProvider>),
}

impl Asker {
    async fn billed_cost(&self, call: &str) -> Option<Result<BilledCost, ProviderError>> {
        match self {
            Self::Stt(stt) => stt.billed_cost(call).await,
            Self::Tts(tts) => tts.billed_cost(call).await,
        }
    }
}

/// The side of the provider built for the key of `call` in `state` that
/// made it; `None` when the key is no longer at its place in the entry,
/// `[billing]` no longer lets the gateway read the bill, or the provider has
/// no such side.
fn asker(state: &AppState, call: &Call) -> Option<Asker> {
    let entry = state.config().providers.get(&call.entry)?;
    let same_key = entry
        .credentials
        .get(call.credential)
        .is_some_and(|key| key.to_string() == call.reference);
    if !same_key || !reads_bills(state.config(), &entry.kind) {
        return None;
    }
    let provider = state.providers().provider(&call.entry, call.credential)?;
    match call.side.as_str() {
        "stt" => provider.stt.clone().map(Asker::Stt),
        "tts" => provider.tts.clone().map(Asker::Tts),
        _ => None,
    }
}

/// The next reading of `due` after one that found nothing yet: at the next
/// time of [`LOOKS_AFTER`], and not before the next round; unknown after
/// the last.
fn again(due: &DueCall, now: u64) -> Looked {
    let next = usize::try_from(due.looks).map_or(usize::MAX, |looks| looks.saturating_add(1));
    match LOOKS_AFTER.get(next) {
        Some(after) => Looked::Again(
            due.at
                .saturating_add(*after)
                .max(now.saturating_add(EVERY.as_secs())),
        ),
        None => Looked::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn due(looks: u32) -> DueCall {
        DueCall {
            request_id: 1,
            position: 0,
            looks,
            at: 1_000,
            call: Call {
                call: "a".to_owned(),
                side: "stt".to_owned(),
                entry: "deepgram".to_owned(),
                credential: 0,
                reference: "env:K".to_owned(),
                first_look_at: 1_120,
            },
        }
    }

    #[test]
    fn a_call_is_read_two_ten_and_thirty_minutes_after_its_request_then_never() {
        assert_eq!(first_look(1_000), 1_120);
        assert_eq!(again(&due(0), 1_120), Looked::Again(1_600));
        assert_eq!(again(&due(1), 1_600), Looked::Again(2_800));
        assert_eq!(again(&due(2), 2_800), Looked::Unknown);
    }

    #[test]
    fn a_late_reading_waits_for_the_next_round() {
        assert_eq!(again(&due(0), 5_000), Looked::Again(5_030));
    }

    #[test]
    fn only_short_plain_ids_are_kept() {
        assert!(is_call_id("0a1b2c3d-4e5f-6789-abcd-ef0123456789"));
        assert!(!is_call_id(""));
        assert!(!is_call_id("a b"));
        assert!(!is_call_id("../x"));
        assert!(!is_call_id(&"a".repeat(MAX_CALL_ID + 1)));
    }
}
