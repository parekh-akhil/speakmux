//! When a report is made, and its sending.

use std::sync::Arc;
use std::time::Duration;

use axum::http::{HeaderValue, header};
use speakmux_store::{NextReport, SentReport, Store, StoreError, TelemetryNote};

use super::Telemetry;
use super::report::{Report, WEEK, monday};
use crate::app::AppState;
use crate::billing::Current;
use crate::models::unix_now;

/// How often the gateway looks whether a report is due.
pub const EVERY: Duration = Duration::from_secs(900);

/// How long after the start the gateway looks first: early enough for one that
/// runs only minutes at a time, and late enough to have a state to look with.
const FIRST_AFTER: Duration = Duration::from_secs(30);

/// How long after a report did not arrive it is tried again.
pub const RETRY: Duration = Duration::from_secs(6 * 3_600);

/// The longest one sending may take.
const SEND_TIMEOUT: Duration = Duration::from_secs(20);

/// The part of the week in which reports are due. Its last two days are for
/// those that did not arrive.
const DUE_WITHIN: u64 = 5 * 86_400;

/// Looks [`FIRST_AFTER`] the start and then every [`EVERY`] whether a report
/// is due, with the state `current` gives, for as long as it gives one, and at
/// once when `telemetry` tells that they were turned off. It does so with the
/// counts off or held too: then nothing may be kept of the time before.
pub(crate) async fn run(current: Current, telemetry: Telemetry) {
    tokio::time::sleep(FIRST_AFTER).await;
    let mut every = tokio::time::interval(EVERY);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = every.tick() => {}
            () = telemetry.told() => {}
        }
        let Some(state) = current() else {
            return;
        };
        if let Err(error) = tick(&state, unix_now()).await {
            tracing::warn!("the usage counts could not be kept in the store: {error}");
        }
    }
}

/// Sends the report that is due at `now`, if one is, and notes what comes
/// next. What the gateway does every [`EVERY`]; a test calls it with a time
/// of its own.
///
/// # Errors
///
/// The store's error. A report that does not arrive is no error.
#[doc(hidden)]
pub async fn tick(state: &AppState, now: u64) -> Result<(), StoreError> {
    let Some(admin) = state.admin() else {
        return Ok(());
    };
    let store = admin.store();
    let before = store_call(&store, Store::telemetry).await?;
    let mut note = before.clone();
    let sends = state.telemetry().sends(state.config());
    let stopped = state.telemetry().was_stopped();
    if stopped || !sends {
        // Nothing is kept of a time in which nothing may be sent.
        (note.since, note.next) = (None, None);
    }
    let due = sends && plan(&mut note, now);
    if note != before
        && let Err(error) = keep(&store, &note).await
    {
        if stopped {
            state.telemetry().still_stopped();
        }
        return Err(error);
    }
    let Some(next) = note.next.clone().filter(|_| due) else {
        return Ok(());
    };
    let counts = {
        let week = next.week;
        store_call(&store, move |store| store.counts(week, week + WEEK)).await?
    };
    let report = Report::new(
        next.week,
        next.once.clone(),
        &counts,
        state.config(),
        state.telemetry(),
    );
    let text = report.text();
    if send(state, text.clone()).await {
        note.sent = Some(SentReport {
            week: next.week,
            at: now,
            report: text,
        });
        note.next = None;
        tracing::info!(
            "the usage counts of the week from {} were sent; `speakmux telemetry show` shows them",
            report.week
        );
    } else {
        note.next = Some(NextReport {
            due_at: now + RETRY.as_secs(),
            ..next
        });
    }
    keep(&store, &note).await
}

/// Brings `note` up to `now` for a gateway whose counts are on, and says
/// whether its next report is due.
fn plan(note: &mut TelemetryNote, now: u64) -> bool {
    // A clock that was ahead has left a time that is still to come.
    let since = note.since.map_or(now, |since| since.min(now));
    note.since = Some(since);
    let this_week = monday(now);
    let week = this_week.saturating_sub(WEEK);
    let sent = note.sent.as_ref().is_some_and(|sent| sent.week >= week);
    if week < since || sent {
        note.next = None;
        return false;
    }
    if note.next.as_ref().is_none_or(|next| next.week != week) {
        // Without random numbers there is no report this time; the next look
        // tries again.
        let (Some(once), Some(within)) = (random(), random()) else {
            note.next = None;
            return false;
        };
        let left = (this_week + DUE_WITHIN).saturating_sub(now).max(1);
        note.next = Some(NextReport {
            week,
            once: format!("{once:016x}"),
            due_at: now + within % left,
        });
    }
    note.next.as_ref().is_some_and(|next| next.due_at <= now)
}

fn random() -> Option<u64> {
    let mut bytes = [0_u8; 8];
    getrandom::fill(&mut bytes).ok()?;
    Some(u64::from_le_bytes(bytes))
}

/// Sends `report`, and says whether it arrived. That it did not is written to
/// the log for who looks for it, and shown nowhere.
async fn send(state: &AppState, report: String) -> bool {
    let Some(address) = &state.telemetry().address else {
        return false;
    };
    // Loading the configuration made sure that the proxy is there.
    let Some(http) = state.clients().get(state.config().route_to(Some(address))) else {
        return false;
    };
    let sent = http
        .post(address.clone())
        .header(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )
        .timeout(SEND_TIMEOUT)
        .body(report)
        .send()
        .await;
    let problem = match sent {
        Ok(answer) if answer.status().is_success() => return true,
        Ok(answer) => format!("the answer had status {}", answer.status().as_u16()),
        Err(error) if error.is_timeout() => "no answer in time".to_owned(),
        Err(_) => "the address could not be reached".to_owned(),
    };
    tracing::debug!("the usage counts were not sent, and are tried again later: {problem}");
    false
}

async fn keep(store: &Arc<Store>, note: &TelemetryNote) -> Result<(), StoreError> {
    let note = note.clone();
    store_call(store, move |store| store.keep_telemetry(&note)).await
}

/// `call` with `store`, on a thread that may wait for the disk. When that
/// thread ends early, which only the end of the program does, the answer is
/// that of nothing kept.
async fn store_call<T: Default + Send + 'static>(
    store: &Arc<Store>,
    call: impl FnOnce(&Store) -> Result<T, StoreError> + Send + 'static,
) -> Result<T, StoreError> {
    let store = Arc::clone(store);
    tokio::task::spawn_blocking(move || call(&store))
        .await
        .unwrap_or_else(|_| Ok(T::default()))
}
