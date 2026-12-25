//! The usage log: one row per speech request and one per attempt of it,
//! read back for the web page's Activity and Usage.
//!
//! A row holds no text, audio, prompt, voice, key or header: only what
//! [`Request`] and [`Attempt`] name.

use rusqlite::{OptionalExtension, Row, Transaction, params, params_from_iter, types::Value};

use crate::{Store, StoreError, seconds};

/// The most rows [`Store::activity`] gives at once.
pub const MAX_PAGE: u32 = 200;

/// The most rows [`Store::requests_between`] gives, so that an export of a
/// long range cannot hold the whole log in memory.
pub const MAX_EXPORT: u32 = 100_000;

/// The outcome of a request or an attempt that answered.
pub const OK: &str = "ok";

/// The outcome of a request whose answer began and broke off, because the
/// provider failed part-way.
pub const STREAM_BROKEN: &str = "stream_broken";

/// The outcome of a request for a streamed answer whose client left before
/// the end. It is no failure.
pub const CLIENT_CLOSED: &str = "client_closed";

/// One speech request, as the gateway logs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// When it ended, in seconds since 1970.
    pub at: u64,
    /// `app` for the public API, `playground` for the web page's Speak and
    /// Listen.
    pub source: String,
    /// `stt` or `tts`.
    pub side: String,
    /// The model the request named, or a note in its place when it may be a
    /// key.
    pub model: String,
    /// The chain, when the model named one.
    pub route: Option<String>,
    /// The provider entry that answered.
    pub service: Option<String>,
    /// The model that answered.
    pub answered_model: Option<String>,
    /// [`OK`], the code of the error the request was answered with,
    /// [`STREAM_BROKEN`] or [`CLIENT_CLOSED`].
    pub outcome: String,
    /// The HTTP status of the answer; 499 when the client left before there
    /// was one.
    pub status: u16,
    /// The time the answer took, in milliseconds: for one that was sent on
    /// while it was made, until its end, and for a live transcription, how
    /// long it was open.
    pub latency_ms: u64,
    /// Whether it was a live transcription.
    pub live: bool,
    /// How an answer was sent on while it was made: `provider`, as the
    /// provider made it, or `pieces`, one finished piece of the text after
    /// the other. `None` for a whole answer.
    pub streamed: Option<String>,
    /// The time until the first sound of such an answer, in milliseconds;
    /// for a live transcription, from its first audio to its first words.
    pub first_ms: Option<u64>,
    /// The length of the audio: the upload of a transcription, the speech
    /// of a synthesis. `None` when it is not known.
    pub audio_seconds: Option<f64>,
    /// The characters of the text of a synthesis.
    pub characters: Option<u64>,
    /// The language the request named or the answer reported.
    pub language: Option<String>,
    /// The estimated cost in US dollars, when a price is known.
    pub cost_usd: Option<f64>,
    /// The date of the price the cost comes from.
    pub price_as_of: Option<String>,
    /// How the cost was estimated: `length`, `tokens` or
    /// `tokens_from_length`, when there is a cost.
    pub cost_basis: Option<String>,
    /// The rupees to a dollar the cost was converted at, when its price was
    /// in rupees.
    pub inr_per_usd: Option<f64>,
    /// Whose price the cost comes from: `manifest`, the price speakmux
    /// ships, or `settings`, one of `[prices]`; when there is a cost.
    pub price_from: Option<String>,
    /// What the provider billed for the request, in US dollars, once every
    /// call of it is billed. Kept as [`None`] by [`Store::record`]; read
    /// back as the provider's own figure.
    pub billed_usd: Option<f64>,
    /// Where the reading of the provider's bill stands: [`WAITING`],
    /// [`BILLED`] or [`UNKNOWN`]; `None` for a request whose provider
    /// reports no bill. Kept by [`Store::record`] as [`WAITING`] when the
    /// entry has calls.
    pub billed: Option<String>,
    /// The app that made it: the access key's number, when it was one.
    pub app_key: Option<i64>,
    /// The app that made it: the name of its access key, or of the
    /// variable of a key of `[server.auth]`. Read back, the name an access
    /// key has now.
    pub app: Option<String>,
}

/// One attempt of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// The target, as `provider/model`.
    pub target: String,
    /// [`OK`], or the code of its error or of the gateway's refusal.
    pub outcome: String,
    /// The time it took, in milliseconds.
    pub latency_ms: u64,
    /// The HTTP status the provider answered a failure with.
    pub provider_status: Option<u16>,
}

/// A request to keep, with its attempts in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The request.
    pub request: Request,
    /// Its attempts, in order.
    pub attempts: Vec<Attempt>,
    /// The calls whose billed cost is to be read from the provider, in
    /// order; empty when the provider reports no bill.
    pub calls: Vec<Call>,
}

/// One call of a request whose billed cost is read from the provider later,
/// with the key that made it, so that the same key asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// The id the provider gave the call.
    pub call: String,
    /// `stt` or `tts`.
    pub side: String,
    /// The provider entry that made it.
    pub entry: String,
    /// The place of the key in the entry's list, from 0.
    pub credential: usize,
    /// The reference of that key, `env:NAME` or `secret:NAME`; never the
    /// key.
    pub reference: String,
    /// When to read it first, in seconds since 1970.
    pub first_look_at: u64,
}

/// A call whose billed cost is due to be read ([`Store::due_calls`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueCall {
    /// The number of the request it belongs to.
    pub request_id: i64,
    /// Its place among the calls of the request.
    pub position: u32,
    /// How many times it was read before.
    pub looks: u32,
    /// When the request ended, in seconds since 1970.
    pub at: u64,
    /// The call, with the key that made it.
    pub call: Call,
}

/// What a reading of one call found ([`Store::call_looked`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Looked {
    /// The provider billed this many US dollars.
    Billed(f64),
    /// Not known yet: read it again at this time, in seconds since 1970.
    Again(u64),
    /// It will not be known: the provider did not record it in time, the
    /// key may not read it, or the key is gone.
    Unknown,
}

/// A request whose provider's bill is being read.
pub const WAITING: &str = "waiting";

/// A request every call of which the provider billed.
pub const BILLED: &str = "billed";

/// A request whose provider's bill will not be known.
pub const UNKNOWN: &str = "unknown";

/// A request read back, with its number and how many attempts it had.
#[derive(Debug, Clone, PartialEq)]
pub struct Logged {
    /// Its number, larger for a later request.
    pub id: i64,
    /// The request.
    pub request: Request,
    /// How many attempts it had.
    pub attempts: u32,
}

/// Which requests [`Store::activity`] gives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// From this time on, in seconds since 1970.
    pub from: u64,
    /// Before this time.
    pub to: u64,
    /// Only this side, `stt` or `tts`.
    pub side: Option<String>,
    /// Only requests that answered (`Some(true)`), those whose client left
    /// before the end included, or failed (`Some(false)`).
    pub answered: Option<bool>,
    /// Only requests this provider entry answered or was tried for.
    pub service: Option<String>,
    /// Only this source, `app` or `playground`.
    pub source: Option<String>,
    /// Only requests of the app of this name.
    pub app: Option<String>,
}

/// The sums of one group of requests.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sums {
    /// How many requests.
    pub requests: u64,
    /// How many of them failed; a client that left is no failure.
    pub failures: u64,
    /// Their audio, in seconds, where known.
    pub audio_seconds: f64,
    /// Their characters.
    pub characters: u64,
    /// The mean time until an answer, in milliseconds: until the first
    /// sound of one that was sent on while it was made. 0 without requests.
    pub mean_latency_ms: u64,
    /// The sum of the estimated costs that are known, in US dollars.
    pub cost_usd: f64,
    /// How many requests that answered have neither an estimate nor a
    /// billed cost.
    pub unpriced: u64,
    /// The sum of what providers billed, for the requests whose bill is
    /// known, in US dollars.
    pub billed_usd: f64,
    /// How many requests have a known bill.
    pub billed: u64,
    /// The best sum of what the requests cost, in US dollars: the bill
    /// where it is known, the estimate elsewhere.
    pub spent_usd: f64,
}

/// The sums of the requests of one service, or of one model of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// The provider entry that answered, or `None` for requests no service
    /// answered.
    pub service: Option<String>,
    /// The model that answered; `None` in the sums by service.
    pub model: Option<String>,
    /// `stt` or `tts`, in the sums by model; `None` in the sums by
    /// service.
    pub side: Option<String>,
    /// The sums.
    pub sums: Sums,
}

/// The sums of one day.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// The start of the day, in seconds since 1970.
    pub start: u64,
    /// The sums.
    pub sums: Sums,
}

/// The sums of the requests of one app.
#[derive(Debug, Clone, PartialEq)]
pub struct AppGroup {
    /// `app` or `playground`.
    pub source: String,
    /// The app's name, as [`Request::app`] reads; `None` for the
    /// playground and for requests made without a key.
    pub app: Option<String>,
    /// The sums.
    pub sums: Sums,
}

/// What [`Store::usage`] gives for a range of time.
#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    /// Every request of the range.
    pub total: Sums,
    /// By the service that answered, the most requests first.
    pub by_service: Vec<Group>,
    /// By the service and model that answered, the most requests first.
    pub by_model: Vec<Group>,
    /// By the source and the app that made them, the most requests first.
    pub by_app: Vec<AppGroup>,
    /// By day, the earliest first; a day without requests is left out.
    pub by_day: Vec<Day>,
    /// The oldest date of a price a cost of the range comes from.
    pub prices_as_of: Option<String>,
}

/// The columns of a request, in the order [`logged`] reads them.
const COLUMNS: &str = "id, at, source, side, model, route, service, answered_model, outcome, \
                       status, latency_ms, audio_seconds, characters, language, cost_usd, \
                       price_as_of, (SELECT count(*) FROM attempts WHERE request_id = id), \
                       app_key, \
                       coalesce((SELECT name FROM access_keys WHERE access_keys.id = app_key), app), \
                       cost_basis, inr_per_usd, price_from, billed_usd, billed, streamed, first_ms, \
                       live";

/// The name of the app of a request: its access key's name now, or the
/// name it had.
const APP: &str = "coalesce((SELECT name FROM access_keys WHERE access_keys.id = app_key), app)";

/// The sums of the requests in `FROM requests WHERE ...`. How long a live
/// transcription was open is the client's time, so the mean leaves it out.
const SUMS: &str = "count(*), \
                    coalesce(sum(outcome NOT IN ('ok', 'client_closed')), 0), \
                    coalesce(sum(audio_seconds), 0.0), \
                    coalesce(sum(characters), 0), \
                    coalesce(avg(CASE live WHEN 0 THEN coalesce(first_ms, latency_ms) END), 0.0), \
                    coalesce(sum(cost_usd), 0.0), \
                    coalesce(sum(outcome = 'ok' AND cost_usd IS NULL AND billed_usd IS NULL), 0), \
                    coalesce(sum(billed_usd), 0.0), \
                    count(billed_usd), \
                    coalesce(sum(coalesce(billed_usd, cost_usd)), 0.0)";

impl Store {
    /// Keeps `entries`, in one transaction: all or none.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails; then nothing
    /// is kept.
    pub fn record(&self, entries: &[Entry]) -> Result<(), StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        for entry in entries {
            insert(&transaction, entry)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Removes every request that ended before `before`, with its attempts,
    /// every call to a provider's own API that ended before it and every
    /// daily bill of a day that ended before it, and gives how many requests
    /// were removed.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn prune_usage(&self, before: u64) -> Result<usize, StoreError> {
        let connection = self.connection();
        let removed = connection.execute(
            "DELETE FROM requests WHERE at < ?1",
            params![seconds(before)],
        )?;
        connection.execute(
            "DELETE FROM passed_calls WHERE at < ?1",
            params![seconds(before)],
        )?;
        connection.execute(
            "DELETE FROM daily_bills WHERE day + 86400 <= ?1",
            params![seconds(before)],
        )?;
        Ok(removed)
    }

    /// Up to `limit` requests (at most [`MAX_PAGE`]) that `filter` lets
    /// through, the newest first, from before the request numbered `after`
    /// when it is given.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn activity(
        &self,
        filter: &Filter,
        after: Option<i64>,
        limit: u32,
    ) -> Result<Vec<Logged>, StoreError> {
        let (mut conditions, mut values) = filtered(filter);
        if let Some(after) = after {
            conditions.push("id < ?".to_owned());
            values.push(Value::Integer(after));
        }
        values.push(Value::Integer(i64::from(limit.clamp(1, MAX_PAGE))));
        let sql = format!(
            "SELECT {COLUMNS} FROM requests WHERE {} ORDER BY id DESC LIMIT ?",
            conditions.join(" AND ")
        );
        let connection = self.connection();
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(params_from_iter(values), logged)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Up to [`MAX_EXPORT`] requests that ended from `from` to before `to`,
    /// the earliest first.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn requests_between(&self, from: u64, to: u64) -> Result<Vec<Logged>, StoreError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM requests WHERE at >= ?1 AND at < ?2 ORDER BY id LIMIT ?3"
        );
        let connection = self.connection();
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(params![seconds(from), seconds(to), MAX_EXPORT], logged)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The request numbered `id`, with its attempts in order, or `None`
    /// when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails.
    pub fn request(&self, id: i64) -> Result<Option<(Logged, Vec<Attempt>)>, StoreError> {
        let connection = self.connection();
        let found = connection
            .query_row(
                &format!("SELECT {COLUMNS} FROM requests WHERE id = ?1"),
                params![id],
                logged,
            )
            .optional()?;
        let Some(found) = found else {
            return Ok(None);
        };
        let mut statement = connection.prepare(
            "SELECT target, outcome, latency_ms, provider_status FROM attempts \
             WHERE request_id = ?1 ORDER BY position",
        )?;
        let attempts = statement
            .query_map(params![id], |row| {
                Ok(Attempt {
                    target: row.get(0)?,
                    outcome: row.get(1)?,
                    latency_ms: whole(row.get(2)?),
                    provider_status: row
                        .get::<_, Option<i64>>(3)?
                        .and_then(|status| u16::try_from(status).ok()),
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(Some((found, attempts)))
    }

    /// Up to `limit` calls whose billed cost is due to be read at `now`,
    /// the earliest due first.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn due_calls(&self, now: u64, limit: u32) -> Result<Vec<DueCall>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(
            "SELECT b.request_id, b.position, b.looks, r.at, b.call, b.side, b.entry, \
             b.credential, b.reference, b.next_at FROM billed_calls b \
             JOIN requests r ON r.id = b.request_id \
             WHERE b.state = 'waiting' AND b.next_at <= ?1 \
             ORDER BY b.next_at, b.request_id, b.position LIMIT ?2",
        )?;
        let rows = statement.query_map(params![seconds(now), limit], |row| {
            Ok(DueCall {
                request_id: row.get(0)?,
                position: u32::try_from(row.get::<_, i64>(1)?).unwrap_or(u32::MAX),
                looks: u32::try_from(row.get::<_, i64>(2)?).unwrap_or(u32::MAX),
                at: whole(row.get(3)?),
                call: Call {
                    call: row.get(4)?,
                    side: row.get(5)?,
                    entry: row.get(6)?,
                    credential: usize::try_from(row.get::<_, i64>(7)?).unwrap_or(usize::MAX),
                    reference: row.get(8)?,
                    first_look_at: whole(row.get(9)?),
                },
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Keeps what a reading of the call at `position` of the request
    /// numbered `request_id` found. Once no call of the request waits, the
    /// request's bill is set: [`BILLED`] with the sum of the calls when
    /// every call was billed, [`UNKNOWN`] otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails; then nothing
    /// is kept.
    pub fn call_looked(
        &self,
        request_id: i64,
        position: u32,
        looked: Looked,
    ) -> Result<(), StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let (state, usd, next_at) = match looked {
            Looked::Billed(usd) => (BILLED, Some(usd), None),
            Looked::Again(at) => (WAITING, None, Some(seconds(at))),
            Looked::Unknown => (UNKNOWN, None, None),
        };
        transaction.execute(
            "UPDATE billed_calls SET state = ?3, usd = ?4, next_at = ?5, looks = looks + 1 \
             WHERE request_id = ?1 AND position = ?2",
            params![request_id, position, state, usd, next_at],
        )?;
        transaction.execute(
            "UPDATE requests SET \
             billed = CASE \
                 WHEN EXISTS (SELECT 1 FROM billed_calls WHERE request_id = ?1 \
                     AND state = 'waiting') THEN 'waiting' \
                 WHEN EXISTS (SELECT 1 FROM billed_calls WHERE request_id = ?1 \
                     AND state = 'unknown') THEN 'unknown' \
                 ELSE 'billed' END, \
             billed_usd = CASE \
                 WHEN EXISTS (SELECT 1 FROM billed_calls WHERE request_id = ?1 \
                     AND state != 'billed') THEN NULL \
                 ELSE (SELECT sum(usd) FROM billed_calls WHERE request_id = ?1) END \
             WHERE id = ?1",
            params![request_id],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// The sums of the requests that ended from `from` to before `to`, by
    /// service, by model and by day. A day starts at midnight
    /// `offset_seconds` east of UTC, so that the days are those of the
    /// reader's clock.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails.
    pub fn usage(&self, from: u64, to: u64, offset_seconds: i64) -> Result<Usage, StoreError> {
        let connection = self.connection();
        let range = params![seconds(from), seconds(to)];
        let total = connection.query_row(
            &format!("SELECT {SUMS} FROM requests WHERE at >= ?1 AND at < ?2"),
            range,
            |row| sums(row, 0),
        )?;
        let mut by_service = connection.prepare(&format!(
            "SELECT service, {SUMS} FROM requests WHERE at >= ?1 AND at < ?2 \
             GROUP BY service ORDER BY count(*) DESC, service"
        ))?;
        let by_service = by_service
            .query_map(range, |row| {
                Ok(Group {
                    service: row.get(0)?,
                    model: None,
                    side: None,
                    sums: sums(row, 1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut by_model = connection.prepare(&format!(
            "SELECT service, answered_model, side, {SUMS} FROM requests \
             WHERE at >= ?1 AND at < ?2 AND service IS NOT NULL \
             GROUP BY service, answered_model, side ORDER BY count(*) DESC, service, answered_model"
        ))?;
        let by_model = by_model
            .query_map(range, |row| {
                Ok(Group {
                    service: row.get(0)?,
                    model: row.get(1)?,
                    side: row.get(2)?,
                    sums: sums(row, 3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut by_app = connection.prepare(&format!(
            "SELECT source, {APP} AS name, {SUMS} FROM requests WHERE at >= ?1 AND at < ?2 \
             GROUP BY source, name ORDER BY count(*) DESC, source, name"
        ))?;
        let by_app = by_app
            .query_map(range, |row| {
                Ok(AppGroup {
                    source: row.get(0)?,
                    app: row.get(1)?,
                    sums: sums(row, 2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut by_day = connection.prepare(&format!(
            "SELECT ((at + ?3) / 86400) * 86400 - ?3 AS day, {SUMS} FROM requests \
             WHERE at >= ?1 AND at < ?2 GROUP BY day ORDER BY day"
        ))?;
        let by_day = by_day
            .query_map(params![seconds(from), seconds(to), offset_seconds], |row| {
                Ok(Day {
                    start: whole(row.get(0)?),
                    sums: sums(row, 1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let prices_as_of = connection.query_row(
            "SELECT min(price_as_of) FROM requests WHERE at >= ?1 AND at < ?2",
            range,
            |row| row.get(0),
        )?;
        Ok(Usage {
            total,
            by_service,
            by_model,
            by_app,
            by_day,
            prices_as_of,
        })
    }
}

/// Keeps one request and its attempts.
fn insert(transaction: &Transaction<'_>, entry: &Entry) -> Result<(), StoreError> {
    let request = &entry.request;
    transaction.execute(
        "INSERT INTO requests (at, source, side, model, route, service, answered_model, outcome, \
         status, latency_ms, audio_seconds, characters, language, cost_usd, price_as_of, \
         app_key, app, cost_basis, inr_per_usd, price_from, billed, streamed, first_ms, live) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, \
         ?18, ?19, ?20, ?21, ?22, ?23, ?24)",
        params![
            seconds(request.at),
            request.source,
            request.side,
            request.model,
            request.route,
            request.service,
            request.answered_model,
            request.outcome,
            request.status,
            seconds(request.latency_ms),
            request.audio_seconds,
            request.characters.map(seconds),
            request.language,
            request.cost_usd,
            request.price_as_of,
            request.app_key,
            request.app,
            request.cost_basis,
            request.inr_per_usd,
            request.price_from,
            (!entry.calls.is_empty()).then_some(WAITING),
            request.streamed,
            request.first_ms.map(seconds),
            request.live,
        ],
    )?;
    let id = transaction.last_insert_rowid();
    for (position, call) in (0_i64..).zip(&entry.calls) {
        transaction.execute(
            "INSERT INTO billed_calls (request_id, position, call, side, entry, credential, \
             reference, state, looks, next_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9)",
            params![
                id,
                position,
                call.call,
                call.side,
                call.entry,
                i64::try_from(call.credential).unwrap_or(i64::MAX),
                call.reference,
                WAITING,
                seconds(call.first_look_at),
            ],
        )?;
    }
    for (position, attempt) in (0_i64..).zip(&entry.attempts) {
        transaction.execute(
            "INSERT INTO attempts (request_id, position, target, outcome, latency_ms, \
             provider_status) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                position,
                attempt.target,
                attempt.outcome,
                seconds(attempt.latency_ms),
                attempt.provider_status,
            ],
        )?;
    }
    Ok(())
}

/// The conditions and values of `filter`, for a `WHERE` of numbered
/// requests.
fn filtered(filter: &Filter) -> (Vec<String>, Vec<Value>) {
    let mut conditions = vec!["at >= ?".to_owned(), "at < ?".to_owned()];
    let mut values = vec![
        Value::Integer(seconds(filter.from)),
        Value::Integer(seconds(filter.to)),
    ];
    if let Some(side) = &filter.side {
        conditions.push("side = ?".to_owned());
        values.push(Value::Text(side.clone()));
    }
    if let Some(source) = &filter.source {
        conditions.push("source = ?".to_owned());
        values.push(Value::Text(source.clone()));
    }
    if let Some(app) = &filter.app {
        conditions.push(format!("{APP} = ?"));
        values.push(Value::Text(app.clone()));
    }
    match filter.answered {
        Some(true) => conditions.push("outcome IN ('ok', 'client_closed')".to_owned()),
        Some(false) => conditions.push("outcome NOT IN ('ok', 'client_closed')".to_owned()),
        None => {}
    }
    if let Some(service) = &filter.service {
        conditions.push(
            "(service = ? OR EXISTS (SELECT 1 FROM attempts WHERE request_id = id \
             AND target LIKE ? ESCAPE '\\'))"
                .to_owned(),
        );
        values.push(Value::Text(service.clone()));
        values.push(Value::Text(format!("{}/%", like_escaped(service))));
    }
    (conditions, values)
}

/// `text` with the wildcards of `LIKE` escaped by `\`.
fn like_escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// A request read with [`COLUMNS`].
fn logged(row: &Row<'_>) -> rusqlite::Result<Logged> {
    Ok(Logged {
        id: row.get(0)?,
        request: Request {
            at: whole(row.get(1)?),
            source: row.get(2)?,
            side: row.get(3)?,
            model: row.get(4)?,
            route: row.get(5)?,
            service: row.get(6)?,
            answered_model: row.get(7)?,
            outcome: row.get(8)?,
            status: row.get(9)?,
            latency_ms: whole(row.get(10)?),
            audio_seconds: row.get(11)?,
            characters: row.get::<_, Option<i64>>(12)?.map(whole),
            language: row.get(13)?,
            cost_usd: row.get(14)?,
            price_as_of: row.get(15)?,
            app_key: row.get(17)?,
            app: row.get(18)?,
            cost_basis: row.get(19)?,
            inr_per_usd: row.get(20)?,
            price_from: row.get(21)?,
            billed_usd: row.get(22)?,
            billed: row.get(23)?,
            streamed: row.get(24)?,
            first_ms: row.get::<_, Option<i64>>(25)?.map(whole),
            live: row.get(26)?,
        },
        attempts: u32::try_from(row.get::<_, i64>(16)?).unwrap_or(u32::MAX),
    })
}

/// The sums read with [`SUMS`], from column `first` on.
fn sums(row: &Row<'_>, first: usize) -> rusqlite::Result<Sums> {
    let mean: f64 = row.get(first + 4)?;
    Ok(Sums {
        requests: whole(row.get(first)?),
        failures: whole(row.get(first + 1)?),
        audio_seconds: row.get(first + 2)?,
        characters: whole(row.get(first + 3)?),
        // A mean of whole milliseconds, rounded, fits a u64.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        mean_latency_ms: mean.round().max(0.0) as u64,
        cost_usd: row.get(first + 5)?,
        unpriced: whole(row.get(first + 6)?),
        billed_usd: row.get(first + 7)?,
        billed: whole(row.get(first + 8)?),
        spent_usd: row.get(first + 9)?,
    })
}

/// A whole number SQLite stores, as a `u64`; a negative one, which the
/// store never writes, as 0.
fn whole(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}
