//! The numbers sent to an OpenTelemetry collector, or a service that takes
//! what one does, over OTLP and HTTP: `[metrics.otlp]`.
//!
//! One task sends them every `interval_seconds` to the target of the
//! configuration that serves now, and once more when the gateway stops. A
//! sending never slows a request, takes at most [`SEND_TIMEOUT`] and is not
//! tried again before its next turn: the totals of the next one hold what
//! the last one lost, and with `delta` so does what is sent as added since
//! the last sending that arrived. The first of several failures is written
//! to the log, and so is the first sending that arrives after them.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use axum::http::{HeaderMap, HeaderValue, header};
use speakmux_core::config::Temporality;
use tokio::sync::Notify;
use tokio::time::Instant;
use url::Url;

use super::series::{Kind, Labels, Series, Value};
use super::{Metrics, Now, Shared, Snapshot, protobuf};
use crate::models::unix_now;
use crate::realtime::Places;
use crate::usage::UsageLog;

/// The longest one sending may take.
pub const SEND_TIMEOUT: Duration = Duration::from_secs(10);

/// The longest the last sending may hold up the end of the gateway, a wait
/// for one in progress included: less than what `speakmux stop`, systemd and
/// launchd allow after `shutdown_grace_ms`.
pub const LAST_TIMEOUT: Duration = Duration::from_secs(3);

/// Where the numbers go, and what goes with them.
#[derive(Clone)]
pub(crate) struct Target {
    pub(crate) http: reqwest::Client,
    pub(crate) address: Url,
    /// The owner's headers, whose values may be keys: they are marked so
    /// that no `Debug` output shows one.
    pub(crate) headers: HeaderMap,
    pub(crate) interval: Duration,
    pub(crate) temporality: Temporality,
    /// What is read at the moment of a sending.
    pub(crate) sessions: Places,
    pub(crate) usage: Option<UsageLog>,
}

/// The numbers of the state that serves now, while they are on. Every state of
/// a gateway shares it, so that the last sending is that of the settings the
/// gateway ends with and not of those it started with.
#[derive(Clone, Default)]
pub(crate) struct Latest(Arc<Mutex<Option<Metrics>>>);

impl Latest {
    pub(crate) fn set(&self, metrics: Option<Metrics>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = metrics;
    }

    pub(crate) fn get(&self) -> Option<Metrics> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// How the sending goes.
#[derive(Default)]
pub(crate) struct Push {
    state: Mutex<State>,
    /// One sending at a time: with `delta`, two would count the same numbers.
    turn: tokio::sync::Mutex<()>,
    /// Tells the task that sends of another target.
    moved: Arc<Notify>,
}

#[derive(Default)]
struct State {
    target: Option<Target>,
    /// Whether the task that sends runs.
    runs: bool,
    /// The numbers of the last sending that arrived.
    arrived: Option<Arrived>,
    outcome: Outcome,
}

/// How the last sendings went, for the status.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// When one last arrived, in seconds since 1970.
    pub arrived_at: Option<u64>,
    /// Why the last one did not arrive, when it did not. It holds no address
    /// and no key.
    pub problem: Option<String>,
}

/// What a sending that arrived held.
struct Arrived {
    at: u64,
    series: BTreeMap<(&'static str, Labels), Series>,
}

/// The numbers of one sending: totals, or what was added.
pub(super) struct Moved {
    pub(super) since: u64,
    pub(super) at: u64,
    pub(super) series: Vec<(Labels, Series)>,
}

impl Push {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How the last sendings went.
    pub(crate) fn outcome(&self) -> Outcome {
        self.state().outcome.clone()
    }
}

impl Metrics {
    /// Sends the numbers to `target` from now on, or for `None`, nowhere. It
    /// needs a running Tokio runtime.
    pub(crate) fn send_to(&self, target: Option<Target>) {
        let mut state = self.push().state();
        let start = target.is_some() && !state.runs;
        state.runs |= start;
        if target.is_none() {
            // What arrived is kept: the counting goes on, and with `delta` a
            // target that is set again must not get those numbers twice.
            state.outcome = Outcome::default();
        }
        state.target = target;
        drop(state);
        self.push().moved.notify_one();
        if start {
            tokio::spawn(run(Arc::downgrade(&self.0), Arc::clone(&self.push().moved)));
        }
    }

    /// Sends the numbers once, when they are sent anywhere: what the end of
    /// the gateway does. It takes at most [`LAST_TIMEOUT`].
    pub(crate) async fn send_last(&self) {
        if tokio::time::timeout(LAST_TIMEOUT, self.send())
            .await
            .is_err()
        {
            tracing::warn!(
                "the last metrics did not arrive at the endpoint of `[metrics.otlp]` in time"
            );
        }
    }

    async fn send(&self) {
        let _turn = self.push().turn.lock().await;
        let Some(target) = self.push().state().target.clone() else {
            return;
        };
        let snapshot = self.snapshot(Now {
            sessions: target.sessions.open(),
            dropped: target.usage.as_ref().map_or(0, UsageLog::dropped),
        });
        let moved = match target.temporality {
            Temporality::Cumulative => Moved::totals(&snapshot),
            Temporality::Delta => Moved::since(&snapshot, self.push().state().arrived.as_ref()),
        };
        let body = protobuf::request(&self.0.resource, &moved, target.temporality);
        let sent = target
            .http
            .post(target.address.clone())
            .headers(target.headers.clone())
            .header(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/x-protobuf"),
            )
            .timeout(SEND_TIMEOUT)
            .body(body)
            .send()
            .await;
        let problem = match sent {
            Ok(answer) if answer.status().is_success() => None,
            Ok(answer) => Some(format!(
                "it answered with status {}",
                answer.status().as_u16()
            )),
            Err(error) if error.is_timeout() => Some("it did not answer in time".to_owned()),
            // The error's own text names the address, whose path may be a key.
            Err(_) => Some("it could not be reached".to_owned()),
        };
        self.note(problem, snapshot);
    }

    /// Keeps how a sending of `snapshot` went, and logs a change.
    fn note(&self, problem: Option<String>, snapshot: Snapshot) {
        let mut state = self.push().state();
        match (&state.outcome.problem, &problem) {
            (None, Some(problem)) => tracing::warn!(
                "the metrics did not arrive at the endpoint of `[metrics.otlp]`: {problem}"
            ),
            (Some(_), None) => {
                tracing::info!("the metrics arrive at the endpoint of `[metrics.otlp]` again");
            }
            _ => {}
        }
        if problem.is_none() {
            state.outcome.arrived_at = Some(unix_now());
            state.arrived = Some(Arrived {
                at: snapshot.at,
                series: snapshot
                    .series
                    .into_iter()
                    .map(|(labels, series)| ((series.family.name, labels), series))
                    .collect(),
            });
        }
        state.outcome.problem = problem;
    }
}

/// Sends the numbers at every interval, until they are sent nowhere or are
/// gone. An interval that changes counts from the last sending.
async fn run(shared: Weak<Shared>, moved: Arc<Notify>) {
    let mut last = Instant::now();
    loop {
        let interval = {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let mut state = shared.push.state();
            let Some(target) = &state.target else {
                state.runs = false;
                return;
            };
            target.interval
        };
        tokio::select! {
            () = tokio::time::sleep_until(last + interval) => {}
            () = moved.notified() => continue,
        }
        let Some(shared) = shared.upgrade() else {
            return;
        };
        Metrics(shared).send().await;
        last = Instant::now();
    }
}

impl Moved {
    /// The totals of `snapshot`.
    pub(super) fn totals(snapshot: &Snapshot) -> Self {
        Self {
            since: snapshot.since,
            at: snapshot.at,
            series: snapshot.series.clone(),
        }
    }

    /// What `snapshot` has more than `arrived`. A series that did not move
    /// is left out.
    fn since(snapshot: &Snapshot, arrived: Option<&Arrived>) -> Self {
        let Some(arrived) = arrived else {
            return Self::totals(snapshot);
        };
        let series = snapshot.series.iter().filter_map(|(labels, series)| {
            let mut more = series.clone();
            let before = arrived.series.get(&(series.family.name, labels.clone()));
            if series.family.kind == Kind::Now {
                return Some((labels.clone(), more));
            }
            match (&mut more.value, before.map(|before| &before.value)) {
                (Value::Number(number), Some(Value::Number(before))) => {
                    *number -= before;
                    if *number <= 0.0 {
                        return None;
                    }
                }
                (Value::Times(times), Some(Value::Times(before))) => {
                    for (bucket, before) in times.buckets.iter_mut().zip(&before.buckets) {
                        *bucket = bucket.saturating_sub(*before);
                    }
                    times.sum_ms = times.sum_ms.saturating_sub(before.sum_ms);
                    if times.count() == 0 {
                        return None;
                    }
                }
                _ => {}
            }
            Some((labels.clone(), more))
        });
        Self {
            since: arrived.at,
            at: snapshot.at,
            series: series.collect(),
        }
    }
}
