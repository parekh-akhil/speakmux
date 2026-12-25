//! Activity and Usage: the speech requests the usage log keeps, a page at a
//! time, one with its attempts, their sums, and an export as CSV.
//!
//! Ranges are in seconds since 1970, from `from` to before `to`. Without
//! them a range is the last [`DEFAULT_RANGE`] seconds.

use axum::Json;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use speakmux_store::usage::{self, Filter, Group, Logged, MAX_PAGE};
use utoipa::{IntoParams, ToSchema};

use super::session::blocking;
use super::{Admin, AdminError};
use crate::app::AppState;
use crate::models::unix_now;

/// The range without `from` and `to`: the last 30 days.
pub const DEFAULT_RANGE: u64 = 30 * 86_400;

/// The rows of a page without `limit`.
pub const DEFAULT_PAGE: u32 = 50;

/// The largest offset from UTC a reader's clock may have, in minutes.
const MAX_OFFSET_MINUTES: i64 = 18 * 60;

/// One speech request the usage log keeps.
#[derive(Debug, Serialize, ToSchema)]
pub struct ActivityItem {
    /// Its number, larger for a later request.
    pub id: i64,
    /// When it ended, in seconds since 1970.
    pub at: u64,
    /// `app` for the public API, `playground` for Speak and Listen.
    pub source: String,
    /// `stt` for speech to text, `tts` for text to speech.
    pub side: String,
    /// The model the request named, or a note in its place when it may be a
    /// secret.
    pub model: String,
    /// The route, when the model named one.
    pub route: Option<String>,
    /// The service that answered.
    pub service: Option<String>,
    /// The model that answered.
    pub answered_model: Option<String>,
    /// `ok`, the code of the error the request was answered with,
    /// `stream_broken` for an answer that broke off because the service
    /// failed part-way, or `client_closed` for a streamed one whose client
    /// left before the end.
    pub outcome: String,
    /// The HTTP status of the answer; 499 when the client left before there
    /// was one.
    pub status: u16,
    /// The time the answer took, in milliseconds: for a streamed one, until
    /// its end, and for a live transcription, how long it was open.
    pub latency_ms: u64,
    /// Whether it was a live transcription.
    pub live: bool,
    /// How a streamed answer was made: `provider`, sent on as the service
    /// made it, or `pieces`, one finished piece of the text after the other.
    /// `null` for a whole answer.
    pub streamed: Option<String>,
    /// The time until the first sound of a streamed answer, in
    /// milliseconds; for a live transcription, from its first audio to its
    /// first words.
    pub first_ms: Option<u64>,
    /// The length of the audio in seconds, when it is known.
    pub audio_seconds: Option<f64>,
    /// The characters of the text of a synthesis.
    pub characters: Option<u64>,
    /// The language the request named or the answer reported.
    pub language: Option<String>,
    /// The estimated cost in US dollars, when a price is known.
    pub cost_usd: Option<f64>,
    /// The date of the price the cost comes from.
    pub price_as_of: Option<String>,
    /// How the cost was estimated: `length` (from the length of the audio
    /// or text), `tokens` (from the tokens the provider reported) or
    /// `tokens_from_length` (from tokens worked out from the length).
    pub cost_basis: Option<String>,
    /// The rupees to a dollar the cost was converted at, when its price was
    /// in rupees.
    pub inr_per_usd: Option<f64>,
    /// Whose price the cost comes from: `manifest`, the price speakmux
    /// ships, or `settings`, one the owner set in `[prices]`.
    pub price_from: Option<String>,
    /// What the service billed, in US dollars, once it is known.
    pub billed_usd: Option<f64>,
    /// Where the reading of the service's bill stands: `waiting`, `billed`
    /// or `unknown`; `null` for a service that reports no bill.
    pub billed: Option<String>,
    /// How many attempts it took.
    pub attempts: u32,
    /// The app whose key made it: the name its access key has now, or had
    /// when it was deleted, or the name of the variable of a key of
    /// `[server.auth]`. `null` while authentication is off, and for the
    /// playground.
    pub app: Option<String>,
}

/// A page of Activity.
#[derive(Debug, Serialize, ToSchema)]
pub struct Activity {
    /// Whether the gateway logs requests: `[usage] enabled`.
    pub enabled: bool,
    /// The requests, the newest first.
    pub items: Vec<ActivityItem>,
    /// What to send as `cursor` for the next page; `null` on the last.
    pub next_cursor: Option<i64>,
}

/// One attempt of a request.
#[derive(Debug, Serialize, ToSchema)]
pub struct ActivityAttempt {
    /// The target, as `service/model`.
    pub target: String,
    /// `ok`, or the code of its error or of the gateway's refusal.
    pub outcome: String,
    /// The time it took, in milliseconds.
    pub latency_ms: u64,
    /// The HTTP status the service answered a failure with.
    pub provider_status: Option<u16>,
}

/// One request with its attempts.
#[derive(Debug, Serialize, ToSchema)]
pub struct ActivityDetail {
    /// The request.
    pub request: ActivityItem,
    /// Its attempts, in order.
    pub attempts: Vec<ActivityAttempt>,
}

/// The sums of a group of requests.
#[derive(Debug, Serialize, ToSchema)]
pub struct UsageSums {
    /// How many requests.
    pub requests: u64,
    /// How many of them failed; a client that left is no failure.
    pub failures: u64,
    /// Their audio, in seconds, where known.
    pub audio_seconds: f64,
    /// Their characters.
    pub characters: u64,
    /// The mean time until an answer, in milliseconds: until the first
    /// sound of a streamed one.
    pub mean_latency_ms: u64,
    /// The sum of the estimated costs that are known, in US dollars.
    pub cost_usd: f64,
    /// How many requests that answered have neither an estimate nor a
    /// billed cost.
    pub unpriced: u64,
    /// The sum of what services billed, for the requests whose bill is
    /// known, in US dollars.
    pub billed_usd: f64,
    /// How many requests have a known bill.
    pub billed: u64,
    /// The best sum of what the requests cost, in US dollars: the bill where
    /// it is known, the estimate elsewhere.
    pub spent_usd: f64,
}

/// The sums of a service, or of one model of it.
#[derive(Debug, Serialize, ToSchema)]
pub struct UsageGroup {
    /// The service that answered; `null` for requests none answered.
    pub service: Option<String>,
    /// The model that answered; `null` in the sums by service.
    pub model: Option<String>,
    /// `stt` or `tts` in the sums by model; `null` in the sums by service.
    pub side: Option<String>,
    /// The sums.
    pub sums: UsageSums,
}

/// The sums of the requests of one app.
#[derive(Debug, Serialize, ToSchema)]
pub struct UsageApp {
    /// `app` for the public API, `playground` for Speak and Listen.
    pub source: String,
    /// The app's name, as in Activity; `null` for the playground and for
    /// requests made without a key.
    pub app: Option<String>,
    /// The sums.
    pub sums: UsageSums,
}

/// The calls of one app to a provider's own API.
#[derive(Debug, Serialize, ToSchema)]
pub struct UsagePassed {
    /// The service.
    pub service: String,
    /// The app's name, as in Activity; `null` for calls made without a key.
    pub app: Option<String>,
    /// How many calls.
    pub calls: u64,
    /// How many of them failed; a client that left is no failure.
    pub failures: u64,
    /// The size of what was sent, in bytes.
    pub bytes_in: u64,
    /// The size of what came back, in bytes.
    pub bytes_out: u64,
}

/// The sums of one day.
#[derive(Debug, Serialize, ToSchema)]
pub struct UsageDay {
    /// The start of the day on the reader's clock, in seconds since 1970.
    pub start: u64,
    /// The sums.
    pub sums: UsageSums,
}

/// The sums of a range.
#[derive(Debug, Serialize, ToSchema)]
pub struct Usage {
    /// Whether the gateway logs requests: `[usage] enabled`.
    pub enabled: bool,
    /// How many days a request is kept.
    pub retention_days: u32,
    /// The rupees to a dollar that a price in rupees is converted at now:
    /// `[usage] inr_per_usd`. Each request keeps the rate it was converted
    /// at.
    pub inr_per_usd: f64,
    /// The rate used when the settings file sets none.
    pub default_inr_per_usd: f64,
    /// The range, from `from` to before `to`, in seconds since 1970.
    pub from: u64,
    /// The end of the range.
    pub to: u64,
    /// Every request of the range.
    pub total: UsageSums,
    /// By the service that answered, the most requests first.
    pub by_service: Vec<UsageGroup>,
    /// By the service and model that answered, the most requests first.
    pub by_model: Vec<UsageGroup>,
    /// By the app that made them, the most requests first.
    pub by_app: Vec<UsageApp>,
    /// The calls apps made to a provider's own API, by service and app, the
    /// most calls first. They are in no other sum, and what they cost is not
    /// known.
    pub passed: Vec<UsagePassed>,
    /// By day on the reader's clock, the earliest first; a day without
    /// requests is left out.
    pub by_day: Vec<UsageDay>,
    /// The oldest date of a price that a cost of the range comes from.
    pub prices_as_of: Option<String>,
    /// How many requests were not logged since the gateway started, because
    /// they came faster than the log could keep them.
    pub dropped: u64,
    /// What OpenAI billed each day of the range, beside the estimates of the
    /// requests the `openai` entries answered; `null` when the settings file
    /// has no `[billing.openai]`.
    pub openai_billed: Option<OpenAiBilled>,
}

/// What OpenAI billed by day, read from its costs API with the admin key of
/// `[billing.openai]`. OpenAI counts days in UTC, so these days are days in
/// UTC, whatever the reader's clock.
#[derive(Debug, Serialize, ToSchema)]
pub struct OpenAiBilled {
    /// Whether only the costs of one OpenAI API key count
    /// (`[billing.openai] api_key_id`); otherwise every speech-to-text cost of
    /// the organization counts, including requests made without the gateway.
    pub one_key: bool,
    /// The provider entries of kind `openai`, whose requests the estimates
    /// are of.
    pub services: Vec<String>,
    /// When the newest reading was, in seconds since 1970; `null` until the
    /// first reading.
    pub read_at: Option<u64>,
    /// Each day that has a bill or a request, the earliest first.
    pub days: Vec<OpenAiBilledDay>,
}

/// One day in UTC of [`OpenAiBilled`].
#[derive(Debug, Serialize, ToSchema)]
pub struct OpenAiBilledDay {
    /// The start of the day, at midnight UTC, in seconds since 1970.
    pub start: u64,
    /// What OpenAI billed that day, in US dollars; `null` when no reading
    /// has covered the day.
    pub billed_usd: Option<f64>,
    /// The sum of the estimates of the day's requests, in US dollars.
    pub estimated_usd: f64,
    /// How many requests the `openai` entries answered that day.
    pub requests: u64,
}

/// The query of Activity.
#[derive(Debug, IntoParams)]
#[into_params(parameter_in = Query)]
#[allow(dead_code)]
pub struct ActivityQuery {
    /// From this time on, in seconds since 1970. Default: 30 days before
    /// `to`.
    from: Option<u64>,
    /// Before this time. Default: now.
    to: Option<u64>,
    /// `stt` or `tts`.
    side: Option<String>,
    /// `ok` for requests that answered, those whose client left before the
    /// end included; `failed` for the others.
    outcome: Option<String>,
    /// A service that answered or was tried.
    service: Option<String>,
    /// `app` or `playground`.
    source: Option<String>,
    /// The name of an app, as Activity shows it.
    app: Option<String>,
    /// The `next_cursor` of the page before.
    cursor: Option<i64>,
    /// How many rows, from 1 to 200. Default 50.
    limit: Option<u32>,
}

/// The query of Usage and its export.
#[derive(Debug, IntoParams)]
#[into_params(parameter_in = Query)]
#[allow(dead_code)]
pub struct UsageQuery {
    /// From this time on, in seconds since 1970. Default: 30 days before
    /// `to`.
    from: Option<u64>,
    /// Before this time. Default: now.
    to: Option<u64>,
    /// The reader's offset from UTC, in minutes east, from -1080 to 1080, so
    /// that days start at the reader's midnight. Default 0.
    offset_minutes: Option<i64>,
}

/// The requests of a range, a page at a time, the newest first.
#[utoipa::path(
    get,
    path = "/activity",
    tag = "usage",
    params(ActivityQuery),
    responses(
        (status = 200, description = "A page of requests", body = Activity),
        (status = 400, description = "A value of the query is not one this endpoint takes")
    )
)]
pub(crate) async fn activity(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
) -> Result<Json<Activity>, AdminError> {
    let fields = Fields::read(query.as_deref())?;
    let (from, to) = fields.range()?;
    let filter = Filter {
        from,
        to,
        side: fields.one_of("side", &["stt", "tts"])?,
        answered: fields
            .one_of("outcome", &["ok", "failed"])?
            .map(|outcome| outcome == "ok"),
        service: fields.text("service")?,
        source: fields.one_of("source", &["app", "playground"])?,
        app: fields.text("app")?,
    };
    let cursor = fields.number::<i64>("cursor")?;
    let limit = fields.number::<u32>("limit")?.unwrap_or(DEFAULT_PAGE);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(AdminError::InvalidQuery("limit"));
    }
    let admin = admin_of(&state)?;
    let items = blocking(admin, move |store| store.activity(&filter, cursor, limit)).await?;
    let full = u32::try_from(items.len()).is_ok_and(|count| count == limit);
    let next_cursor = items.last().filter(|_| full).map(|last| last.id);
    Ok(Json(Activity {
        enabled: state.config().usage.enabled,
        items: items.into_iter().map(item).collect(),
        next_cursor,
    }))
}

/// One request with its attempts.
#[utoipa::path(
    get,
    path = "/activity/{id}",
    tag = "usage",
    params(("id" = i64, Path, description = "The number of the request")),
    responses(
        (status = 200, description = "The request and its attempts", body = ActivityDetail),
        (status = 404, description = "The usage log keeps no request with this number")
    )
)]
pub(crate) async fn activity_detail(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<ActivityDetail>, AdminError> {
    let admin = admin_of(&state)?;
    let found = blocking(admin, move |store| store.request(id)).await?;
    let (request, attempts) = found.ok_or(AdminError::NoSuchRequest)?;
    Ok(Json(ActivityDetail {
        request: item(request),
        attempts: attempts
            .into_iter()
            .map(|attempt| ActivityAttempt {
                target: attempt.target,
                outcome: attempt.outcome,
                latency_ms: attempt.latency_ms,
                provider_status: attempt.provider_status,
            })
            .collect(),
    }))
}

/// The sums of a range, by service, by model and by day.
#[utoipa::path(
    get,
    path = "/usage",
    tag = "usage",
    params(UsageQuery),
    responses(
        (status = 200, description = "The sums of the range", body = Usage),
        (status = 400, description = "A value of the query is not one this endpoint takes")
    )
)]
pub(crate) async fn usage(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
) -> Result<Json<Usage>, AdminError> {
    let fields = Fields::read(query.as_deref())?;
    let (from, to) = fields.range()?;
    let offset_minutes = fields.number::<i64>("offset_minutes")?.unwrap_or(0);
    if !(-MAX_OFFSET_MINUTES..=MAX_OFFSET_MINUTES).contains(&offset_minutes) {
        return Err(AdminError::InvalidQuery("offset_minutes"));
    }
    let admin = admin_of(&state)?;
    let (sums, passed) = blocking(admin, move |store| {
        let passed = store.passed_sums(from, to)?;
        Ok((store.usage(from, to, offset_minutes * 60)?, passed))
    })
    .await?;
    let openai_billed = match state.openai_reader() {
        Some(reader) => Some(openai_billed(&state, admin, reader, from, to).await?),
        None => None,
    };
    Ok(Json(Usage {
        enabled: state.config().usage.enabled,
        retention_days: state.config().usage.retention_days,
        inr_per_usd: state.config().usage.inr_per_usd,
        default_inr_per_usd: speakmux_core::config::DEFAULT_INR_PER_USD,
        from,
        to,
        total: sums_of(sums.total),
        by_service: sums.by_service.into_iter().map(group).collect(),
        by_model: sums.by_model.into_iter().map(group).collect(),
        by_app: sums
            .by_app
            .into_iter()
            .map(|group| UsageApp {
                source: group.source,
                app: group.app,
                sums: sums_of(group.sums),
            })
            .collect(),
        passed: passed
            .into_iter()
            .map(|sums| UsagePassed {
                service: sums.service,
                app: sums.app,
                calls: sums.calls,
                failures: sums.failures,
                bytes_in: sums.bytes_in,
                bytes_out: sums.bytes_out,
            })
            .collect(),
        by_day: sums
            .by_day
            .into_iter()
            .map(|day| UsageDay {
                start: day.start,
                sums: sums_of(day.sums),
            })
            .collect(),
        prices_as_of: sums.prices_as_of,
        dropped: state.usage().map_or(0, crate::usage::UsageLog::dropped),
        openai_billed,
    }))
}

/// The length of a day, in seconds.
const DAY: u64 = 86_400;

/// What OpenAI billed on the days in UTC that the range from `from` to
/// before `to` touches, beside the estimates of those days.
async fn openai_billed(
    state: &AppState,
    admin: &Admin,
    reader: &crate::daily_bills::OpenAiReader,
    from: u64,
    to: u64,
) -> Result<OpenAiBilled, AdminError> {
    let services: Vec<String> = state
        .config()
        .providers
        .iter()
        .filter(|(_, entry)| entry.kind == crate::daily_bills::KIND)
        .map(|(name, _)| name.clone())
        .collect();
    let start = from - from % DAY;
    let end = to.div_ceil(DAY).saturating_mul(DAY);
    let named = services.clone();
    let (bills, estimates) = blocking(admin, move |store| {
        Ok((
            store.daily_bills(crate::daily_bills::KIND, start, end)?,
            store.estimates_by_utc_day(&named, start, end)?,
        ))
    })
    .await?;
    let read_at = bills.iter().map(|bill| bill.read_at).max();
    let mut days: std::collections::BTreeMap<u64, OpenAiBilledDay> =
        std::collections::BTreeMap::new();
    for estimate in estimates {
        days.insert(
            estimate.day,
            OpenAiBilledDay {
                start: estimate.day,
                billed_usd: None,
                estimated_usd: estimate.estimated_usd,
                requests: estimate.requests,
            },
        );
    }
    for bill in bills {
        days.entry(bill.day)
            .or_insert(OpenAiBilledDay {
                start: bill.day,
                billed_usd: None,
                estimated_usd: 0.0,
                requests: 0,
            })
            .billed_usd = Some(bill.usd);
    }
    Ok(OpenAiBilled {
        one_key: reader.api_key_id.is_some(),
        services,
        read_at,
        days: days.into_values().collect(),
    })
}

/// The requests of a range as CSV, one line each, the earliest first.
#[utoipa::path(
    get,
    path = "/usage.csv",
    tag = "usage",
    params(UsageQuery),
    responses(
        (status = 200, description = "The requests of the range", content_type = "text/csv"),
        (status = 400, description = "A value of the query is not one this endpoint takes")
    )
)]
pub(crate) async fn usage_csv(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
) -> Result<Response, AdminError> {
    let fields = Fields::read(query.as_deref())?;
    let (from, to) = fields.range()?;
    let admin = admin_of(&state)?;
    let rows = blocking(admin, move |store| store.requests_between(from, to)).await?;
    let mut text = String::from(CSV_HEADER);
    for row in &rows {
        csv_line(&mut text, row);
    }
    let disposition = format!("attachment; filename=\"speakmux-usage-{from}-{to}.csv\"");
    let mut response = text.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok(response)
}

/// The first line of the export.
const CSV_HEADER: &str = "id,time_utc,source,side,model,route,service,answered_model,outcome,\
                          status,latency_ms,audio_seconds,characters,language,cost_usd,\
                          price_as_of,attempts,app,cost_basis,inr_per_usd,price_from,\
                          billed_usd,billed,streamed,first_ms,live\n";

/// Adds the line of `row` to `text`.
fn csv_line(text: &mut String, row: &Logged) {
    let request = &row.request;
    let time = jiff::Timestamp::from_second(i64::try_from(request.at).unwrap_or(i64::MAX))
        .map(|time| time.to_string())
        .unwrap_or_default();
    let cells = [
        row.id.to_string(),
        time,
        request.source.clone(),
        request.side.clone(),
        request.model.clone(),
        request.route.clone().unwrap_or_default(),
        request.service.clone().unwrap_or_default(),
        request.answered_model.clone().unwrap_or_default(),
        request.outcome.clone(),
        request.status.to_string(),
        request.latency_ms.to_string(),
        request
            .audio_seconds
            .map(|seconds| format!("{seconds:.3}"))
            .unwrap_or_default(),
        request
            .characters
            .map(|count| count.to_string())
            .unwrap_or_default(),
        request.language.clone().unwrap_or_default(),
        request
            .cost_usd
            .map(|cost| format!("{cost:.8}"))
            .unwrap_or_default(),
        request.price_as_of.clone().unwrap_or_default(),
        row.attempts.to_string(),
        request.app.clone().unwrap_or_default(),
        request.cost_basis.clone().unwrap_or_default(),
        request
            .inr_per_usd
            .map(|rate| rate.to_string())
            .unwrap_or_default(),
        request.price_from.clone().unwrap_or_default(),
        request
            .billed_usd
            .map(|billed| format!("{billed:.8}"))
            .unwrap_or_default(),
        request.billed.clone().unwrap_or_default(),
        request.streamed.clone().unwrap_or_default(),
        request
            .first_ms
            .map(|millis| millis.to_string())
            .unwrap_or_default(),
        request.live.to_string(),
    ];
    let line: Vec<String> = cells.iter().map(|cell| csv_cell(cell)).collect();
    text.push_str(&line.join(","));
    text.push('\n');
}

/// `cell` as a CSV cell: quoted when it holds a comma, a quote or a line
/// break, and with a leading `'` when a spreadsheet would read it as a
/// formula.
pub(crate) fn csv_cell(cell: &str) -> String {
    let formula = cell.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let cell = if formula {
        format!("'{cell}")
    } else {
        cell.to_owned()
    };
    if cell.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell
    }
}

/// The admin of `state`, which every route here has.
fn admin_of(state: &AppState) -> Result<&Admin, AdminError> {
    state.admin().ok_or(AdminError::NotFound)
}

/// A request as the page reads it.
fn item(row: Logged) -> ActivityItem {
    let request = row.request;
    ActivityItem {
        id: row.id,
        at: request.at,
        source: request.source,
        side: request.side,
        model: request.model,
        route: request.route,
        service: request.service,
        answered_model: request.answered_model,
        outcome: request.outcome,
        status: request.status,
        latency_ms: request.latency_ms,
        streamed: request.streamed,
        first_ms: request.first_ms,
        live: request.live,
        audio_seconds: request.audio_seconds,
        characters: request.characters,
        language: request.language,
        cost_usd: request.cost_usd,
        price_as_of: request.price_as_of,
        cost_basis: request.cost_basis,
        inr_per_usd: request.inr_per_usd,
        price_from: request.price_from,
        billed_usd: request.billed_usd,
        billed: request.billed,
        attempts: row.attempts,
        app: request.app,
    }
}

fn sums_of(sums: usage::Sums) -> UsageSums {
    UsageSums {
        requests: sums.requests,
        failures: sums.failures,
        audio_seconds: sums.audio_seconds,
        characters: sums.characters,
        mean_latency_ms: sums.mean_latency_ms,
        cost_usd: sums.cost_usd,
        unpriced: sums.unpriced,
        billed_usd: sums.billed_usd,
        billed: sums.billed,
        spent_usd: sums.spent_usd,
    }
}

fn group(group: Group) -> UsageGroup {
    UsageGroup {
        service: group.service,
        model: group.model,
        side: group.side,
        sums: sums_of(group.sums),
    }
}

/// The fields of a query, each named once at most.
struct Fields(Vec<(String, String)>);

impl Fields {
    /// The fields of `query`; a field named twice is refused.
    fn read(query: Option<&str>) -> Result<Self, AdminError> {
        let pairs: Vec<(String, String)> =
            url::form_urlencoded::parse(query.unwrap_or_default().as_bytes())
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect();
        for (place, (name, _)) in pairs.iter().enumerate() {
            if pairs[..place].iter().any(|(earlier, _)| earlier == name) {
                return Err(AdminError::InvalidQuery("query"));
            }
        }
        Ok(Self(pairs))
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    }

    /// The number `name`, when it is given.
    fn number<T: std::str::FromStr>(&self, name: &'static str) -> Result<Option<T>, AdminError> {
        self.get(name)
            .map(|value| value.parse().map_err(|_| AdminError::InvalidQuery(name)))
            .transpose()
    }

    /// The text `name`, when it is given: 1 to 200 characters.
    fn text(&self, name: &'static str) -> Result<Option<String>, AdminError> {
        self.get(name)
            .map(|value| {
                let length = value.chars().count();
                if (1..=200).contains(&length) {
                    Ok(value.to_owned())
                } else {
                    Err(AdminError::InvalidQuery(name))
                }
            })
            .transpose()
    }

    /// The value `name`, when it is given: one of `allowed`.
    fn one_of(&self, name: &'static str, allowed: &[&str]) -> Result<Option<String>, AdminError> {
        self.get(name)
            .map(|value| {
                if allowed.contains(&value) {
                    Ok(value.to_owned())
                } else {
                    Err(AdminError::InvalidQuery(name))
                }
            })
            .transpose()
    }

    /// `from` and `to`, with their defaults; `from` must be before `to`.
    fn range(&self) -> Result<(u64, u64), AdminError> {
        let to = self.number::<u64>("to")?.unwrap_or_else(|| unix_now() + 1);
        let from = self
            .number::<u64>("from")?
            .unwrap_or_else(|| to.saturating_sub(DEFAULT_RANGE));
        if from >= to {
            return Err(AdminError::InvalidQuery("from"));
        }
        Ok((from, to))
    }
}

#[cfg(test)]
mod tests {
    use super::csv_cell;

    #[test]
    fn a_cell_a_spreadsheet_would_run_gets_a_quote_first() {
        assert_eq!(csv_cell("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(csv_cell("+1"), "'+1");
        assert_eq!(csv_cell("-2"), "'-2");
        assert_eq!(csv_cell("@cmd"), "'@cmd");
        assert_eq!(csv_cell("listen"), "listen");
    }

    #[test]
    fn a_cell_with_a_comma_quote_or_line_break_is_quoted() {
        assert_eq!(csv_cell("a,b"), "\"a,b\"");
        assert_eq!(csv_cell("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_cell("=a,b"), "\"'=a,b\"");
        assert_eq!(csv_cell("two\nlines"), "\"two\nlines\"");
    }
}
