//! The usage log: what the server keeps of each speech request for the web
//! page's Activity and Usage, in the store, without ever slowing a request.
//!
//! The endpoint of a speech request notes its side and size on its answer
//! (`note`). Once the answer is ready, or, for one that is sent on while it
//! is made, once it is over, the log layer ([`log`](crate::log)) builds the
//! row (`entry`) and hands it to the [`UsageLog`], which puts
//! it on a queue of [`QUEUE`] rows and returns at once: when the queue is
//! full the row is dropped and counted. One writer takes up to [`BATCH`]
//! rows, or what arrives within [`BATCH_WINDOW`] of the first, and keeps
//! them in one transaction on a blocking thread. Rows older than the
//! retention are removed at the start and then every [`PRUNE_EVERY`].
//!
//! A row holds the model as the log line shows it, so a model that may be
//! a key is never kept; it holds no text, audio, prompt, voice, key or
//! header.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use speakmux_core::config::{ChainKind, Config};
use speakmux_core::manifest::{Billed, Date, Kind, Price};
use speakmux_core::routing::target::TargetId;
use speakmux_core::routing::trace::Attempt;
use speakmux_core::speech::Tokens;
use speakmux_providers::registry;
use speakmux_store::Store;
use speakmux_store::passed::PassedCall;
use speakmux_store::usage::{self, Call, Entry, OK, Request};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::access::App;
use crate::app::AppState;
use crate::billing;
use crate::error::Code;
use crate::headers::shown_model;
use crate::models::unix_now;

/// The rows the queue holds before a new one is dropped.
pub const QUEUE: usize = 1_024;

/// The most rows written in one transaction.
pub const BATCH: usize = 256;

/// How long the writer waits for more rows after the first of a batch.
pub const BATCH_WINDOW: Duration = Duration::from_secs(1);

/// How often rows past the retention are removed.
pub const PRUNE_EVERY: Duration = Duration::from_secs(3_600);

/// The header of a playground answer that holds its estimated cost in US
/// dollars.
pub const COST_HEADER: &str = "x-speakmux-cost-usd";

/// The header of a playground answer that holds the date of the price its
/// cost comes from.
pub const PRICE_AS_OF_HEADER: &str = "x-speakmux-price-as-of";

/// The length of a day, in seconds.
const DAY: u64 = 86_400;

/// What a row keeps of an estimate from a price speakmux ships.
pub const PRICE_FROM_MANIFEST: &str = "manifest";

/// What a row keeps of an estimate from a price of `[prices]`.
pub const PRICE_FROM_SETTINGS: &str = "settings";

/// What the endpoint of a speech request knows of it that the log layer
/// does not: its side, its size and its language.
#[derive(Debug, Clone)]
pub(crate) struct Facts {
    /// Which way the request went.
    pub side: ChainKind,
    /// Whether it was a live transcription, which may have its own price.
    pub live: bool,
    /// The length of the audio, when it is known.
    pub audio_seconds: Option<f64>,
    /// The characters of the text of a synthesis.
    pub characters: Option<u64>,
    /// The language the request named or the answer reported.
    pub language: Option<String>,
    /// The tokens the provider that answered reported.
    pub tokens: Option<Tokens>,
    /// Whether the request had a prompt.
    pub prompted: bool,
    /// The ids the provider that answered gave its calls, when it gives
    /// them: what its billed cost is read by.
    pub provider_requests: Vec<String>,
}

/// Notes `facts` on `response`, the answer of a speech request, for the
/// usage log.
pub(crate) fn note(mut response: Response, facts: Facts) -> Response {
    response.extensions_mut().insert(facts);
    response
}

/// A row on its way to the store.
enum Row {
    /// A speech request.
    Speech(Box<Entry>),
    /// A call to a provider's own API.
    Passed(PassedCall),
}

/// The usage log of a running server.
#[derive(Clone)]
pub struct UsageLog {
    sender: mpsc::Sender<Row>,
    dropped: Arc<AtomicU64>,
    serving: billing::Serving,
}

impl std::fmt::Debug for UsageLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UsageLog")
            .field("dropped", &self.dropped)
            .finish_non_exhaustive()
    }
}

impl UsageLog {
    /// Starts the writer, the removal of rows older than `retention_days`,
    /// the reading of what providers billed ([`billing`]) and the usage
    /// counts that are made from the rows
    /// ([`telemetry`](crate::telemetry)), on the running Tokio runtime.
    #[must_use]
    pub fn start(store: Arc<Store>, retention_days: u32) -> Self {
        let (sender, receiver) = mpsc::channel(QUEUE);
        let serving = billing::Serving::default();
        tokio::spawn(write(Arc::clone(&store), receiver));
        tokio::spawn(prune(store, retention_days));
        tokio::spawn(billing::run(serving.clone()));
        tokio::spawn(crate::daily_bills::run(serving.clone()));
        tokio::spawn(crate::telemetry::run(serving.clone()));
        Self {
            sender,
            dropped: Arc::new(AtomicU64::new(0)),
            serving,
        }
    }

    /// Reads what providers billed with the state `current` gives: the one
    /// that serves now. A later call replaces an earlier one.
    pub(crate) fn serve_from(&self, current: billing::Current) {
        self.serving.set(current);
    }

    /// Queues `entry` without waiting; a full queue drops it and counts it.
    pub(crate) fn send(&self, entry: Entry) {
        self.queue(Row::Speech(Box::new(entry)));
    }

    /// The same for a call to a provider's own API.
    pub(crate) fn send_passed(&self, call: PassedCall) {
        self.queue(Row::Passed(call));
    }

    fn queue(&self, row: Row) {
        if let Err(mpsc::error::TrySendError::Full(_)) = self.sender.try_send(row) {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// How many rows were dropped since the start because the queue was
    /// full.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

/// Writes the rows of `receiver` in batches until every sender is gone.
async fn write(store: Arc<Store>, mut receiver: mpsc::Receiver<Row>) {
    while let Some(first) = receiver.recv().await {
        let mut batch = vec![first];
        let until = Instant::now() + BATCH_WINDOW;
        while batch.len() < BATCH {
            match tokio::time::timeout_at(until, receiver.recv()).await {
                Ok(Some(entry)) => batch.push(entry),
                Ok(None) | Err(_) => break,
            }
        }
        let store = Arc::clone(&store);
        let count = batch.len();
        let written = tokio::task::spawn_blocking(move || {
            let (mut entries, mut calls) = (Vec::new(), Vec::new());
            for row in batch {
                match row {
                    Row::Speech(entry) => entries.push(*entry),
                    Row::Passed(call) => calls.push(call),
                }
            }
            let kept = store.record(&entries);
            store.record_passed(&calls).and(kept)
        })
        .await;
        match written {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                tracing::warn!(
                    rows = count,
                    "the usage log could not keep requests: {error}"
                );
            }
            Err(error) => {
                tracing::warn!(
                    rows = count,
                    "the usage log could not keep requests: {error}"
                );
            }
        }
    }
}

/// Removes rows older than `retention_days`, now and then every
/// [`PRUNE_EVERY`].
async fn prune(store: Arc<Store>, retention_days: u32) {
    let mut every = tokio::time::interval(PRUNE_EVERY);
    loop {
        every.tick().await;
        let before = unix_now().saturating_sub(u64::from(retention_days) * DAY);
        let store = Arc::clone(&store);
        let removed = tokio::task::spawn_blocking(move || store.prune_usage(before)).await;
        if let Ok(Err(error)) = removed {
            tracing::warn!("the usage log could not remove old requests: {error}");
        }
    }
}

/// What the log layer knows of a finished request.
pub(crate) struct Ended<'a> {
    /// The model the request named.
    pub model: &'a str,
    /// Its attempts.
    pub attempts: &'a [Attempt],
    /// The status of its answer.
    pub status: StatusCode,
    /// The code of its error answer, when it has one.
    pub code: Option<Code>,
    /// The time the answer took, in milliseconds.
    pub latency_ms: u64,
    /// Whether it came from the web page's playground.
    pub playground: bool,
    /// The app whose key let it through, while authentication is on.
    pub app: Option<App>,
    /// How the answer was sent on while it was made, when it was.
    pub streamed: Option<&'static str>,
    /// Whether it was a live transcription.
    pub live: bool,
    /// The time until its first sound or its first words, in milliseconds,
    /// when it was one of these two.
    pub first_ms: Option<u64>,
    /// The outcome of an answer that began and was not completed, or of a
    /// client that left before it.
    pub cut_short: Option<&'static str>,
}

/// The row of a speech request that ended as `ended`, with what its
/// endpoint noted.
pub(crate) fn entry(state: &AppState, facts: &Facts, ended: &Ended<'_>) -> Entry {
    let shows = state.shows(ended.model);
    let model = if shows {
        ended.model.to_owned()
    } else {
        crate::headers::HIDDEN_MODEL.to_owned()
    };
    let route = (shows && state.chain(ended.model).is_some()).then(|| ended.model.to_owned());
    let answered = ended
        .attempts
        .iter()
        .rev()
        .find(|attempt| attempt.outcome.is_ok())
        .filter(|_| went_well(ended.status));
    let at = unix_now();
    let config = state.config();
    let price = answered.and_then(|attempt| {
        let target = &attempt.target;
        priced(config, target, utc_day(at), |kind, day| {
            if facts.live {
                registry::live_price(kind, &target.model, day, facts.language.is_some())
            } else {
                registry::price(kind, facts.side, &target.model, day)
            }
        })
    });
    let billed = Billed {
        kind: match facts.side {
            ChainKind::Stt => Kind::Stt,
            ChainKind::Tts => Kind::Tts,
        },
        audio_seconds: facts.audio_seconds,
        characters: facts.characters,
        tokens: facts.tokens,
        prompted: facts.prompted,
    };
    let estimate = price.and_then(|(price, _)| price.estimate(&billed, config.usage.inr_per_usd));
    let price_as_of = estimate
        .and(price)
        .map(|(price, _)| price.as_of.to_string());
    let price_from = estimate.and(price).map(|(_, from)| from.to_owned());
    let calls = answered
        .map(|attempt| billed_calls(config, attempt, facts, at))
        .unwrap_or_default();
    let outcome = if let Some(outcome) = ended.cut_short {
        outcome.to_owned()
    } else if let Some(code) = ended.code {
        code.as_str().to_owned()
    } else if went_well(ended.status) {
        OK.to_owned()
    } else {
        format!("status_{}", ended.status.as_u16())
    };
    Entry {
        request: Request {
            at,
            source: if ended.playground {
                "playground"
            } else {
                "app"
            }
            .to_owned(),
            side: side(facts.side).to_owned(),
            model,
            route,
            service: answered.map(|attempt| attempt.target.provider.clone()),
            answered_model: answered.map(|attempt| shown_model(&attempt.target.model).to_owned()),
            outcome,
            status: ended.status.as_u16(),
            latency_ms: ended.latency_ms,
            streamed: ended.streamed.map(str::to_owned),
            live: ended.live,
            first_ms: ended.first_ms,
            audio_seconds: facts.audio_seconds,
            characters: facts.characters,
            language: facts.language.clone(),
            cost_usd: estimate.map(|estimate| estimate.usd),
            price_as_of,
            cost_basis: estimate.map(|estimate| estimate.basis.as_str().to_owned()),
            inr_per_usd: estimate.and_then(|estimate| estimate.inr_per_usd),
            price_from,
            billed_usd: None,
            billed: None,
            app_key: match &ended.app {
                Some(App::Key(id)) => Some(*id),
                _ => None,
            },
            app: match &ended.app {
                Some(App::File(name)) => Some(name.clone()),
                _ => None,
            },
        },
        attempts: ended
            .attempts
            .iter()
            .map(|attempt| usage::Attempt {
                target: format!(
                    "{}/{}",
                    attempt.target.provider,
                    shown_model(&attempt.target.model)
                ),
                outcome: attempt.outcome.err().unwrap_or(OK).to_owned(),
                latency_ms: u64::try_from(attempt.latency.as_millis()).unwrap_or(u64::MAX),
                provider_status: attempt.status(),
            })
            .collect(),
        calls,
    }
}

/// The price of `target` on `day` and where it is from: the settings, or
/// else what `listed` finds in the manifest of the target's kind.
fn priced<'c>(
    config: &'c Config,
    target: &TargetId,
    day: Date,
    listed: impl FnOnce(&str, Date) -> Option<&'static Price>,
) -> Option<(&'c Price, &'static str)> {
    if let Some(price) = config.prices.get(&target.provider, &target.model) {
        return Some((price, PRICE_FROM_SETTINGS));
    }
    let entry = config.providers.get(&target.provider)?;
    listed(&entry.kind, day).map(|price| (price, PRICE_FROM_MANIFEST))
}

/// What a live transcription costs while it goes on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LiveRate {
    /// The estimate for one hour of audio, in US dollars.
    pub(crate) usd_per_hour: f64,
    /// The date the price was read.
    pub(crate) as_of: String,
}

/// The rate of a live transcription with `target` that starts now: the one
/// its row is priced at in the end. `named` says whether it names a
/// language, and `prompted` whether it has a prompt.
pub(crate) fn live_rate(
    config: &Config,
    target: &TargetId,
    named: bool,
    prompted: bool,
) -> Option<LiveRate> {
    let (price, _) = priced(config, target, utc_day(unix_now()), |kind, day| {
        registry::live_price(kind, &target.model, day, named)
    })?;
    let hour = Billed {
        kind: Kind::Stt,
        audio_seconds: Some(3_600.0),
        characters: None,
        tokens: None,
        prompted,
    };
    Some(LiveRate {
        usd_per_hour: price.estimate(&hour, config.usage.inr_per_usd)?.usd,
        as_of: price.as_of.to_string(),
    })
}

/// Whether `status` is that of an answer: 2xx, or the 101 of a live
/// transcription.
fn went_well(status: StatusCode) -> bool {
    status.is_success() || status == StatusCode::SWITCHING_PROTOCOLS
}

/// The calls of `answered`, the attempt that answered a request that ended
/// at `at`, whose billed cost the gateway reads
/// ([`billing::reads_bills`]), and none otherwise.
fn billed_calls(config: &Config, answered: &Attempt, facts: &Facts, at: u64) -> Vec<Call> {
    let target = &answered.target;
    let Some(entry) = config.providers.get(&target.provider) else {
        return Vec::new();
    };
    let reads = billing::reads_bills(config, &entry.kind);
    let Some(reference) = entry.credentials.get(target.credential).filter(|_| reads) else {
        return Vec::new();
    };
    facts
        .provider_requests
        .iter()
        .filter(|call| billing::is_call_id(call))
        .map(|call| Call {
            call: call.clone(),
            side: side(facts.side).to_owned(),
            entry: target.provider.clone(),
            credential: target.credential,
            reference: reference.to_string(),
            first_look_at: billing::first_look(at),
        })
        .collect()
}

/// Adds the estimated cost of `entry` to `response`, a playground answer,
/// when it has one.
pub(crate) fn cost_headers(response: &mut Response, entry: &Entry) {
    let (Some(cost), Some(as_of)) = (entry.request.cost_usd, &entry.request.price_as_of) else {
        return;
    };
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&format!("{cost:.8}")) {
        headers.insert(COST_HEADER, value);
    }
    if let Ok(value) = HeaderValue::from_str(as_of) {
        headers.insert(PRICE_AS_OF_HEADER, value);
    }
}

/// The name of `side` in a row.
pub(crate) fn side(side: ChainKind) -> &'static str {
    match side {
        ChainKind::Stt => "stt",
        ChainKind::Tts => "tts",
    }
}

/// The day, in UTC, of `at`, seconds since 1970: the day a price is read
/// for. A time past what a date can hold gives the last day.
fn utc_day(at: u64) -> Date {
    jiff::Timestamp::from_second(i64::try_from(at).unwrap_or(i64::MAX))
        .map(|time| jiff::tz::Offset::UTC.to_datetime(time).date())
        .unwrap_or(Date::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            calls: Vec::new(),
            request: Request {
                billed: None,
                streamed: None,
                first_ms: None,
                live: false,
                billed_usd: None,
                price_from: None,
                at: 1,
                source: "app".to_owned(),
                side: "stt".to_owned(),
                model: "listen".to_owned(),
                route: None,
                service: None,
                answered_model: None,
                outcome: OK.to_owned(),
                status: 200,
                latency_ms: 1,
                audio_seconds: None,
                characters: None,
                language: None,
                cost_usd: None,
                price_as_of: None,
                app_key: None,
                app: None,
                cost_basis: None,
                inr_per_usd: None,
            },
            attempts: Vec::new(),
        }
    }

    #[test]
    fn a_full_queue_drops_the_row_and_counts_it_without_waiting() {
        let (sender, _receiver) = mpsc::channel(2);
        let log = UsageLog {
            sender,
            dropped: Arc::new(AtomicU64::new(0)),
            serving: billing::Serving::default(),
        };

        for _ in 0..5 {
            log.send(entry());
        }

        assert_eq!(log.dropped(), 3);
    }

    #[test]
    fn a_closed_queue_is_not_counted_as_full() {
        let (sender, receiver) = mpsc::channel(2);
        drop(receiver);
        let log = UsageLog {
            sender,
            dropped: Arc::new(AtomicU64::new(0)),
            serving: billing::Serving::default(),
        };

        log.send(entry());

        assert_eq!(log.dropped(), 0);
    }
}
