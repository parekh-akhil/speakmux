//! The calls apps made to a provider's own API through the gateway
//! (pass-through), in a table beside the speech requests: a request there is
//! speech one way or the other and its sums count on that, and what such a
//! call cost is not known.
//!
//! A row holds no query, header, key or body: only what [`PassedCall`] names.

use rusqlite::params;

use crate::{Store, StoreError, seconds};

/// One call to a provider's own API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassedCall {
    /// When it ended, in seconds since 1970.
    pub at: u64,
    /// The provider entry it went to.
    pub service: String,
    /// The method of the request.
    pub method: String,
    /// The endpoint, with the parts an app chooses unfilled, or a note for
    /// one that is not a speech endpoint.
    pub endpoint: String,
    /// The status of the answer; 499 when the client left before there was
    /// one.
    pub status: u16,
    /// `ok`, `status_<n>` for an answer of the provider that is an error, the
    /// code of the gateway's own error, or why the answer was not completed.
    pub outcome: String,
    /// The time until the end of the answer, in milliseconds.
    pub latency_ms: u64,
    /// The size of the request's body.
    pub bytes_in: u64,
    /// The size of the answer's body, as far as it was sent on.
    pub bytes_out: u64,
    /// The app that made it: the access key's number, when it was one.
    pub app_key: Option<i64>,
    /// The app that made it: the name of its access key, or of the variable
    /// of a key of `[server.auth]`. Read back, the name an access key has
    /// now.
    pub app: Option<String>,
}

/// The calls of one app to one provider entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassedSums {
    /// The provider entry.
    pub service: String,
    /// The app, as in [`PassedCall::app`] read back.
    pub app: Option<String>,
    /// How many calls.
    pub calls: u64,
    /// How many of them failed; a client that left is no failure.
    pub failures: u64,
    /// The size of what was sent.
    pub bytes_in: u64,
    /// The size of what came back.
    pub bytes_out: u64,
}

/// The name of the app of a call: its access key's name now, or the name it
/// had.
const APP: &str = "coalesce((SELECT name FROM access_keys WHERE access_keys.id = app_key), app)";

impl Store {
    /// Keeps `calls`, in one transaction: all or none.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails; then nothing
    /// is kept.
    pub fn record_passed(&self, calls: &[PassedCall]) -> Result<(), StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        for call in calls {
            transaction.execute(
                "INSERT INTO passed_calls (at, service, method, endpoint, status, outcome, \
                 latency_ms, bytes_in, bytes_out, app_key, app) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    seconds(call.at),
                    call.service,
                    call.method,
                    call.endpoint,
                    call.status,
                    call.outcome,
                    seconds(call.latency_ms),
                    seconds(call.bytes_in),
                    seconds(call.bytes_out),
                    call.app_key,
                    call.app,
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// The calls that ended from `from` and before `to`, the newest first, at
    /// most `limit`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn passed_calls(
        &self,
        from: u64,
        to: u64,
        limit: u32,
    ) -> Result<Vec<PassedCall>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(&format!(
            "SELECT at, service, method, endpoint, status, outcome, latency_ms, bytes_in, \
                 bytes_out, app_key, {APP} \
                 FROM passed_calls WHERE at >= ?1 AND at < ?2 ORDER BY id DESC LIMIT ?3"
        ))?;
        let whole = |value: i64| u64::try_from(value).unwrap_or(0);
        let calls = statement.query_map(params![seconds(from), seconds(to), limit], |row| {
            Ok(PassedCall {
                at: whole(row.get(0)?),
                service: row.get(1)?,
                method: row.get(2)?,
                endpoint: row.get(3)?,
                status: row.get(4)?,
                outcome: row.get(5)?,
                latency_ms: whole(row.get(6)?),
                bytes_in: whole(row.get(7)?),
                bytes_out: whole(row.get(8)?),
                app_key: row.get(9)?,
                app: row.get(10)?,
            })
        })?;
        Ok(calls.collect::<Result<_, _>>()?)
    }

    /// The sums of the calls that ended from `from` and before `to`, by
    /// service and app, the most calls first.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn passed_sums(&self, from: u64, to: u64) -> Result<Vec<PassedSums>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(&format!(
            "SELECT service, {APP} AS named, count(*), \
             sum(outcome NOT IN ('ok', 'client_closed')), sum(bytes_in), sum(bytes_out) \
             FROM passed_calls WHERE at >= ?1 AND at < ?2 \
             GROUP BY service, named ORDER BY count(*) DESC, service, named"
        ))?;
        let whole = |value: i64| u64::try_from(value).unwrap_or(0);
        let sums = statement.query_map(params![seconds(from), seconds(to)], |row| {
            Ok(PassedSums {
                service: row.get(0)?,
                app: row.get(1)?,
                calls: whole(row.get(2)?),
                failures: whole(row.get(3)?),
                bytes_in: whole(row.get(4)?),
                bytes_out: whole(row.get(5)?),
            })
        })?;
        Ok(sums.collect::<Result<_, _>>()?)
    }
}
