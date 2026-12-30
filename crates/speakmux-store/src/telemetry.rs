//! What the usage counts for the speakmux project need between two runs:
//! since when they are on, the report that waits to be sent, and the last
//! one that was. The counts themselves are read from the usage log.

use rusqlite::{OptionalExtension as _, params};

use crate::{Store, StoreError, seconds};

/// Where the usage counts stand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TelemetryNote {
    /// Since when they are on, in seconds since 1970; `None` while they are
    /// off.
    pub since: Option<u64>,
    /// The report that waits.
    pub next: Option<NextReport>,
    /// The last report that arrived. It stays when they are turned off.
    pub sent: Option<SentReport>,
}

/// A report that waits to be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextReport {
    /// The start of the week it is about, in seconds since 1970.
    pub week: u64,
    /// The random number of this report alone.
    pub once: String,
    /// When it is sent, or tried again, in seconds since 1970.
    pub due_at: u64,
}

/// A report that arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentReport {
    /// The start of the week it was about, in seconds since 1970.
    pub week: u64,
    /// When it arrived, in seconds since 1970.
    pub at: u64,
    /// The report, word for word.
    pub report: String,
}

/// How much the gateway was used in a range of time ([`Store::counts`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    /// Requests for speech to text, live ones not among them.
    pub stt: u64,
    /// Requests for text to speech.
    pub tts: u64,
    /// Live transcriptions.
    pub live: u64,
    /// The provider entries that answered one, in alphabetical order.
    pub services: Vec<String>,
}

impl Store {
    /// Where the usage counts stand; everything `None` when they were never
    /// on.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn telemetry(&self) -> Result<TelemetryNote, StoreError> {
        let connection = self.connection();
        let note = connection
            .query_row(
                "SELECT since, week, once, due_at, sent_week, sent_at, sent FROM telemetry",
                [],
                |row| {
                    let next = match (whole(row, 1)?, row.get(2)?, whole(row, 3)?) {
                        (Some(week), Some(once), Some(due_at)) => {
                            Some(NextReport { week, once, due_at })
                        }
                        _ => None,
                    };
                    let sent = match (whole(row, 4)?, whole(row, 5)?, row.get(6)?) {
                        (Some(week), Some(at), Some(report)) => {
                            Some(SentReport { week, at, report })
                        }
                        _ => None,
                    };
                    Ok(TelemetryNote {
                        since: whole(row, 0)?,
                        next,
                        sent,
                    })
                },
            )
            .optional()?;
        Ok(note.unwrap_or_default())
    }

    /// Keeps `note` in place of the last one.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails; then the
    /// last one stays.
    pub fn keep_telemetry(&self, note: &TelemetryNote) -> Result<(), StoreError> {
        let (next, sent) = (note.next.as_ref(), note.sent.as_ref());
        self.connection().execute(
            "INSERT OR REPLACE INTO telemetry \
             (one, since, week, once, due_at, sent_week, sent_at, sent) \
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                note.since.map(seconds),
                next.map(|next| seconds(next.week)),
                next.map(|next| &next.once),
                next.map(|next| seconds(next.due_at)),
                sent.map(|sent| seconds(sent.week)),
                sent.map(|sent| seconds(sent.at)),
                sent.map(|sent| &sent.report),
            ],
        )?;
        Ok(())
    }

    /// How many requests of the usage log ended from `from` on and before
    /// `to`, in seconds since 1970, those that failed among them, and which
    /// provider entries answered.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails.
    pub fn counts(&self, from: u64, to: u64) -> Result<Counts, StoreError> {
        let connection = self.connection();
        let range = params![seconds(from), seconds(to)];
        let mut counts = connection.query_row(
            "SELECT coalesce(sum(side = 'stt' AND live = 0), 0), coalesce(sum(side = 'tts'), 0), \
                    coalesce(sum(live), 0) \
             FROM requests WHERE at >= ?1 AND at < ?2",
            range,
            |row| {
                Ok(Counts {
                    stt: whole(row, 0)?.unwrap_or(0),
                    tts: whole(row, 1)?.unwrap_or(0),
                    live: whole(row, 2)?.unwrap_or(0),
                    services: Vec::new(),
                })
            },
        )?;
        let mut statement = connection.prepare(
            "SELECT DISTINCT service FROM requests \
             WHERE at >= ?1 AND at < ?2 AND service IS NOT NULL ORDER BY service",
        )?;
        counts.services = statement
            .query_map(range, |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(counts)
    }
}

/// The whole number of zero or more in the column `place`, a time or a count.
fn whole(row: &rusqlite::Row<'_>, place: usize) -> Result<Option<u64>, rusqlite::Error> {
    let value: Option<i64> = row.get(place)?;
    Ok(value.map(|value| u64::try_from(value).unwrap_or(0)))
}
