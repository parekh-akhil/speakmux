//! Numbers about the requests of the gateway, for whoever runs it to read
//! with tools of their own: `[metrics]` (decision record 0018).
//!
//! While the section is on, the log layer ([`log`](crate::log)) counts every
//! request here once it is over: a speech request from the same row that the
//! usage log keeps, so that the numbers are those of Activity and Usage, and
//! any other by its route and status. `endpoint` answers `GET /metrics`
//! with them in the text format of Prometheus, and [`otlp`] sends them to an
//! OpenTelemetry collector. While it is off nothing is counted and there is
//! no such path.
//!
//! # What a number is kept by
//!
//! By the names the owner gave in the configuration (a route, a provider
//! entry, a model) and by fixed words of the gateway (an outcome, a side). A
//! name an app sent that the configuration does not have counts as
//! [`UNKNOWN`], so an app cannot make series without end. No text, audio,
//! prompt, voice, key, language, address or name of an app is kept.

pub(crate) mod endpoint;
pub mod otlp;
mod protobuf;
mod series;
mod text;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use speakmux_store::usage::{Attempt, Entry};

pub(crate) use endpoint::Door;
use otlp::Push;
use series::{Family, Labels, Series, Value};

/// The path of the numbers.
pub const METRICS: &str = "/metrics";

/// What a request that names a model the configuration does not have counts
/// under.
pub const UNKNOWN: &str = "(unknown)";

/// The upper bounds of the times of whole requests and of calls, in
/// milliseconds.
const REQUEST_BOUNDS: &[u64] = &[
    100, 250, 500, 1_000, 2_500, 5_000, 10_000, 20_000, 30_000, 60_000, 120_000,
];

/// The upper bounds of the times to a first sound or first words, in
/// milliseconds.
const FIRST_BOUNDS: &[u64] = &[
    50, 100, 200, 300, 500, 750, 1_000, 1_500, 2_500, 5_000, 10_000,
];

const REQUESTS: Family = Family::count(
    "speakmux.requests",
    "",
    "Speech requests that ended, by how they ended.",
);
const REQUEST_TIME: Family = Family::times(
    "speakmux.request.duration",
    REQUEST_BOUNDS,
    "Time from a speech request to the end of its answer. Live transcriptions are not in it.",
);
const FIRST_OUTPUT: Family = Family::times(
    "speakmux.first_output",
    FIRST_BOUNDS,
    "Time to the first sound of streamed speech, or to the first words of streamed text.",
);
const ATTEMPTS: Family = Family::count(
    "speakmux.provider.attempts",
    "",
    "Calls of one model of a provider, by how they ended.",
);
const REFUSALS: Family = Family::count(
    "speakmux.provider.refusals",
    "",
    "Requests the gateway did not send to a model of a provider that cannot take them, by why.",
);
const ATTEMPT_TIME: Family = Family::times(
    "speakmux.provider.attempt.duration",
    REQUEST_BOUNDS,
    "Time a call of one model of a provider took.",
);
const AUDIO: Family = Family::count(
    "speakmux.audio",
    "s",
    "Seconds of audio that were transcribed.",
);
const CHARACTERS: Family = Family::count(
    "speakmux.characters",
    "",
    "Characters of text that were spoken.",
);
const COST: Family = Family::count(
    "speakmux.estimated_cost.usd",
    "",
    "Estimated cost in US dollars, as Usage shows it. It is not what a provider billed.",
);
const RESPONSES: Family = Family::count(
    "speakmux.http.responses",
    "",
    "Answers to every HTTP request, by the path of the route and the status.",
);
const SESSIONS: Family = Family::now(
    "speakmux.live_sessions",
    "Live transcriptions that are open now.",
);
const DROPPED: Family = Family::count(
    "speakmux.usage_rows.dropped",
    "",
    "Requests the usage log could not keep because it was too busy.",
);
const BUILD: Family = Family::now(
    "speakmux.build_info",
    "Always 1; the label is the version of speakmux.",
);

/// Every family, in the order they are listed.
#[cfg(test)]
const FAMILIES: [Family; 12] = [
    REQUESTS,
    REQUEST_TIME,
    FIRST_OUTPUT,
    ATTEMPTS,
    ATTEMPT_TIME,
    AUDIO,
    CHARACTERS,
    COST,
    RESPONSES,
    SESSIONS,
    DROPPED,
    BUILD,
];

/// The numbers of a running gateway. The clones share them, and a reload of
/// the configuration keeps them.
#[derive(Clone)]
pub struct Metrics(Arc<Shared>);

struct Shared {
    /// When the counting began.
    since: SystemTime,
    series: Mutex<BTreeMap<(&'static str, Labels), Series>>,
    /// What tells these numbers from those of another gateway where they are
    /// sent.
    resource: Labels,
    /// How the sending over OpenTelemetry goes.
    push: Push,
}

/// What is read at the moment the numbers are asked for.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Now {
    /// The live transcriptions that are open.
    pub(crate) sessions: u32,
    /// The rows the usage log dropped.
    pub(crate) dropped: u64,
}

/// The numbers at one moment.
pub(crate) struct Snapshot {
    /// When the counting began, in nanoseconds since 1970.
    pub(crate) since: u64,
    /// The moment, in nanoseconds since 1970.
    pub(crate) at: u64,
    /// Every series, those of one family next to each other.
    pub(crate) series: Vec<(Labels, Series)>,
}

impl std::fmt::Debug for Metrics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Metrics").finish_non_exhaustive()
    }
}

impl Default for Metrics {
    fn default() -> Self {
        // Made for each run, so it says nothing of the computer.
        let instance = random_hex().unwrap_or_default();
        Self(Arc::new(Shared {
            since: SystemTime::now(),
            series: Mutex::default(),
            resource: Labels::of([
                ("service.name", "speakmux"),
                ("service.version", env!("CARGO_PKG_VERSION")),
                ("service.instance.id", &instance),
            ]),
            push: Push::default(),
        }))
    }
}

impl Metrics {
    /// Counts an answer of the route `path` with `status`.
    pub(crate) fn response(&self, path: &str, status: u16) {
        self.add(&[(
            RESPONSES,
            Labels::of([("path", path), ("status", &status.to_string())]),
            1.0,
        )]);
    }

    /// Counts a speech request that ended as `entry` says. `route` is the
    /// route or model it named, when the configuration has it.
    pub(crate) fn speech(&self, entry: &Entry, route: Option<&str>) {
        let request = &entry.request;
        let side = request.side.as_str();
        let route = route.unwrap_or(UNKNOWN);
        let provider = request.service.as_deref().unwrap_or_default();
        let model = request.answered_model.as_deref().unwrap_or_default();
        let answered = || Labels::of([("side", side), ("provider", provider), ("model", model)]);
        let measured = || Labels::of([("provider", provider), ("model", model)]);

        let mut counts = vec![(
            REQUESTS,
            Labels::of([
                ("side", side),
                ("route", route),
                ("provider", provider),
                ("model", model),
                ("outcome", &request.outcome),
                ("source", &request.source),
            ]),
            1.0,
        )];
        let mut times = Vec::new();
        if !request.live {
            let labels = Labels::of([("side", side), ("route", route)]);
            times.push((REQUEST_TIME, labels, request.latency_ms));
        }
        if let Some(first) = request.first_ms {
            times.push((FIRST_OUTPUT, answered(), first));
        }
        // What nobody answered was neither heard nor spoken.
        if request.service.is_some() {
            // The row of a speech has the length of its sound here.
            if let Some(seconds) = request.audio_seconds
                && side == "stt"
            {
                counts.push((AUDIO, measured(), seconds));
            }
            if let Some(characters) = request.characters {
                counts.push((CHARACTERS, measured(), whole(characters)));
            }
            if let Some(cost) = request.cost_usd {
                counts.push((COST, answered(), cost));
            }
        }
        for attempt in &entry.attempts {
            let (provider, model) = attempt
                .target
                .split_once('/')
                .unwrap_or((&attempt.target, ""));
            let tried = [("provider", provider), ("model", model)];
            let [name, of] = tried;
            let labels = Labels::of([name, of, ("outcome", attempt.outcome.as_str())]);
            // A model that was not called says nothing about its provider.
            if refused(attempt) {
                counts.push((REFUSALS, labels, 1.0));
                continue;
            }
            counts.push((ATTEMPTS, labels, 1.0));
            times.push((ATTEMPT_TIME, Labels::of(tried), attempt.latency_ms));
        }
        self.add(&counts);
        self.time(times);
    }

    /// The numbers now.
    pub(crate) fn snapshot(&self, now: Now) -> Snapshot {
        let mut kept: BTreeMap<_, _> = self
            .0
            .series
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let version = Labels::of([("version", env!("CARGO_PKG_VERSION"))]);
        for (family, labels, value) in [
            (SESSIONS, Labels::default(), f64::from(now.sessions)),
            (DROPPED, Labels::default(), whole(now.dropped)),
            (BUILD, version, 1.0),
        ] {
            let series = Series {
                family,
                value: Value::Number(value),
            };
            kept.insert((family.name, labels), series);
        }
        Snapshot {
            since: nanos(self.0.since),
            at: nanos(SystemTime::now()),
            series: kept
                .into_iter()
                .map(|((_, labels), series)| (labels, series))
                .collect(),
        }
    }

    /// How the sending over OpenTelemetry goes.
    pub(crate) fn push(&self) -> &Push {
        &self.0.push
    }

    fn add(&self, counts: &[(Family, Labels, f64)]) {
        let mut series = self.0.series.lock().unwrap_or_else(PoisonError::into_inner);
        for (family, labels, more) in counts {
            series
                .entry((family.name, labels.clone()))
                .or_insert_with(|| Series::new(*family))
                .add(*more);
        }
    }

    fn time(&self, times: Vec<(Family, Labels, u64)>) {
        let mut series = self.0.series.lock().unwrap_or_else(PoisonError::into_inner);
        for (family, labels, took) in times {
            series
                .entry((family.name, labels))
                .or_insert_with(|| Series::new(family))
                .observe(took);
        }
    }
}

/// Whether the gateway refused the target of `attempt` itself, for what the
/// model cannot take, and called nobody. A provider that answers the same took
/// time or gave a status.
fn refused(attempt: &Attempt) -> bool {
    let code = attempt.outcome.as_str();
    attempt.latency_ms == 0
        && attempt.provider_status.is_none()
        && (code.starts_with("unsupported_")
            || matches!(code, "input_too_large" | "invalid_request"))
}

/// 16 random bytes as hexadecimal digits; `None` when the system gives none.
fn random_hex() -> Option<String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// `count` as the numbers are kept. Above 2^53 the last digits are rounded.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn whole(count: u64) -> f64 {
    count as f64
}

/// `time` in nanoseconds since 1970.
fn nanos(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "tests.rs"]
pub(crate) mod tests;
