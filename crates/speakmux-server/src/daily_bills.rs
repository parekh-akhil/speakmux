//! What OpenAI billed each day, read from its costs API with the admin key
//! of `[billing.openai]` (decision record 0012).
//!
//! OpenAI reports costs by day only, so a day's cost cannot be matched to
//! the requests of that day: it is kept by day, beside the estimates of the
//! requests the `openai` entries answered that day, and Usage shows the two
//! side by side. Every [`EVERY`] the gateway reads the last [`DAYS`] days,
//! so that a day OpenAI is still counting is read again until it settles.
//! The first reading is [`FIRST_AFTER`] after the start.
//!
//! A reading never slows a request: it runs apart from them, and takes at
//! most [`READ_TIMEOUT`]. A refused admin key is written to the log once a
//! reading, never the key.

use std::sync::Arc;
use std::time::Duration;

use speakmux_core::speech::{Credential, ProviderError};
use speakmux_providers::openai::{self, costs};
use url::Url;

use crate::app::AppState;
use crate::billing::Serving;
use crate::models::unix_now;

/// How often the days are read.
pub const EVERY: Duration = Duration::from_secs(3_600);

/// How long after the start the first reading waits.
pub const FIRST_AFTER: Duration = Duration::from_secs(60);

/// How many days each reading asks for: today in UTC and the six before.
pub const DAYS: u32 = 7;

/// The longest one reading may take.
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// The kind the readings are kept under.
pub const KIND: &str = "openai";

/// The length of a day, in seconds.
const DAY: u64 = 86_400;

/// The admin key of `[billing.openai]`, resolved, and the API key whose
/// costs count. Its `Debug` output never shows the key.
#[derive(Clone)]
pub struct OpenAiReader {
    pub(crate) admin_key: Credential,
    pub(crate) api_key_id: Option<String>,
}

impl std::fmt::Debug for OpenAiReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiReader")
            .field("api_key_id", &self.api_key_id)
            .finish_non_exhaustive()
    }
}

/// Why a reading stopped.
#[derive(Debug)]
pub enum DailyBillsError {
    /// OpenAI refused or could not answer.
    Provider(ProviderError),
    /// The reading took longer than [`READ_TIMEOUT`].
    Timeout,
    /// The store could not keep the days.
    Store(speakmux_store::StoreError),
    /// A task of the store stopped before it ended.
    Stopped,
}

impl std::fmt::Display for DailyBillsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Provider(error) => error.fmt(f),
            Self::Timeout => f.write_str("OpenAI's costs API gave no answer in time"),
            Self::Store(error) => error.fmt(f),
            Self::Stopped => f.write_str("a task of the store stopped before it ended"),
        }
    }
}

impl std::error::Error for DailyBillsError {}

/// Reads the days every [`EVERY`], the first time [`FIRST_AFTER`] the
/// start, with the state `serving` gives, for as long as the server runs.
pub(crate) async fn run(serving: Serving) {
    tokio::time::sleep(FIRST_AFTER).await;
    let mut every = tokio::time::interval(EVERY);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        let Some(state) = serving.state() else {
            continue;
        };
        let Ok(base) = Url::parse(openai::BASE_URL) else {
            continue;
        };
        if let Err(error) = read_daily_bills(&state, unix_now(), &base).await {
            tracing::warn!("the usage log could not read what OpenAI billed: {error}");
        }
    }
}

/// Reads the [`DAYS`] days up to `now` from OpenAI's costs API under
/// `base_url`, through the proxy the configuration names for it, and keeps
/// them; gives how many days were kept. It reads
/// nothing, and gives 0, when `state` has no `[billing.openai]` or no usage
/// log. What the background reading does every [`EVERY`]; a test calls it
/// with the address of a local server.
///
/// # Errors
///
/// OpenAI's error, a [`DailyBillsError::Timeout`], or the store's error.
#[doc(hidden)]
pub async fn read_daily_bills(
    state: &AppState,
    now: u64,
    base_url: &Url,
) -> Result<usize, DailyBillsError> {
    let (Some(reader), Some(admin), Some(_)) =
        (state.openai_reader(), state.admin(), state.usage())
    else {
        return Ok(0);
    };
    let route = state.config().route_of_openai_billing();
    // Loading the configuration made sure that the proxy is there.
    let Some(http) = state.clients().get(route) else {
        return Ok(0);
    };
    let start = (now - now % DAY).saturating_sub(u64::from(DAYS - 1) * DAY);
    let read = costs::daily_costs(
        http,
        base_url,
        &reader.admin_key,
        start,
        DAYS,
        reader.api_key_id.as_deref(),
    );
    let days = tokio::time::timeout(READ_TIMEOUT, read)
        .await
        .map_err(|_| DailyBillsError::Timeout)?
        .map_err(DailyBillsError::Provider)?;
    let kept: Vec<(u64, f64)> = days.iter().map(|day| (day.start, day.usd)).collect();
    let count = kept.len();
    let store = Arc::clone(&admin.store());
    tokio::task::spawn_blocking(move || store.keep_daily_bills(KIND, &kept, now))
        .await
        .map_err(|_| DailyBillsError::Stopped)?
        .map_err(DailyBillsError::Store)?;
    Ok(count)
}
