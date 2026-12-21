//! What a provider that reports its costs only by day billed each day, kept
//! beside the estimates of the requests of that day: OpenAI's costs API
//! gives a total a day, which cannot be matched to single requests.
//!
//! A day is a day in UTC, as the provider counts it, kept by the second its
//! start is at. A reading of a day replaces the one before, since the
//! provider may add to a day until it has ended and been counted.

use rusqlite::params;

use crate::{Store, StoreError, seconds};

/// What one provider billed on one day.
#[derive(Debug, Clone, PartialEq)]
pub struct DailyBill {
    /// The kind of the provider, such as `openai`.
    pub kind: String,
    /// The start of the day, at midnight UTC, in seconds since 1970.
    pub day: u64,
    /// What was billed, in US dollars.
    pub usd: f64,
    /// When it was read, in seconds since 1970.
    pub read_at: u64,
}

/// The estimates of the requests of one day in UTC.
#[derive(Debug, Clone, PartialEq)]
pub struct DayEstimate {
    /// The start of the day, at midnight UTC, in seconds since 1970.
    pub day: u64,
    /// How many requests the services answered that day.
    pub requests: u64,
    /// The sum of their estimates that are known, in US dollars.
    pub estimated_usd: f64,
}

impl Store {
    /// Keeps what `kind` billed on each of `days`, `(start of the day,
    /// dollars)`, read at `read_at`, in one transaction: each replaces what
    /// was kept for its day. A cost that is not a finite number of zero or
    /// more is left out.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails; then nothing
    /// is kept.
    pub fn keep_daily_bills(
        &self,
        kind: &str,
        days: &[(u64, f64)],
        read_at: u64,
    ) -> Result<(), StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        for (day, usd) in days {
            if !(usd.is_finite() && *usd >= 0.0) {
                continue;
            }
            transaction.execute(
                "INSERT INTO daily_bills (kind, day, usd, read_at) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (kind, day) DO UPDATE SET usd = excluded.usd, \
                 read_at = excluded.read_at",
                params![kind, seconds(*day), usd, seconds(read_at)],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// What `kind` billed on the days that start from `from` and before
    /// `to`, the earliest first.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn daily_bills(
        &self,
        kind: &str,
        from: u64,
        to: u64,
    ) -> Result<Vec<DailyBill>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(
            "SELECT kind, day, usd, read_at FROM daily_bills \
             WHERE kind = ?1 AND day >= ?2 AND day < ?3 ORDER BY day",
        )?;
        let bills = statement
            .query_map(params![kind, seconds(from), seconds(to)], |row| {
                Ok(DailyBill {
                    kind: row.get(0)?,
                    day: whole(row.get(1)?),
                    usd: row.get(2)?,
                    read_at: whole(row.get(3)?),
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(bills)
    }

    /// The estimates of the requests that the provider entries `services`
    /// answered from `from` and before `to`, by day in UTC, the earliest
    /// first; a day without such requests is left out.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn estimates_by_utc_day(
        &self,
        services: &[String],
        from: u64,
        to: u64,
    ) -> Result<Vec<DayEstimate>, StoreError> {
        if services.is_empty() {
            return Ok(Vec::new());
        }
        let connection = self.connection();
        let places: Vec<String> = (0..services.len())
            .map(|place| format!("?{}", place + 3))
            .collect();
        let mut statement = connection.prepare(&format!(
            "SELECT (at / 86400) * 86400 AS day, count(*), coalesce(sum(cost_usd), 0.0) \
             FROM requests WHERE at >= ?1 AND at < ?2 AND service IN ({}) \
             GROUP BY day ORDER BY day",
            places.join(", ")
        ))?;
        let mut values: Vec<rusqlite::types::Value> =
            vec![seconds(from).into(), seconds(to).into()];
        values.extend(services.iter().map(|service| service.clone().into()));
        let days = statement
            .query_map(rusqlite::params_from_iter(values), |row| {
                Ok(DayEstimate {
                    day: whole(row.get(0)?),
                    requests: whole(row.get(1)?),
                    estimated_usd: row.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(days)
    }
}

/// A whole number SQLite gives back as a `u64`; a negative one is 0.
fn whole(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}
