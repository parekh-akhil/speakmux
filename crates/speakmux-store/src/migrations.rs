//! The tables of the store and how each version of them is reached.
//!
//! The version of the tables is SQLite's `user_version`. Each migration
//! brings the tables from one version to the next, in a transaction of its
//! own, so a file is never left between two versions. A migration is never
//! changed once released; a change is a new one at the end.

use std::path::Path;

use rusqlite::Connection;

use crate::StoreError;

/// Every migration, in order: the one at place `n` brings version `n` to
/// `n + 1`.
const MIGRATIONS: &[&str] = &[
    // 1: the admin and the sessions.
    "CREATE TABLE admin (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         password_hash TEXT NOT NULL,
         changed_at INTEGER NOT NULL
     ) STRICT;
     CREATE TABLE sessions (
         id_hash BLOB PRIMARY KEY CHECK (length(id_hash) = 32),
         created_at INTEGER NOT NULL,
         last_seen_at INTEGER NOT NULL
     ) STRICT;
     CREATE INDEX sessions_by_last_seen ON sessions (last_seen_at);",
    // 2: the usage log, with no text, audio, key or header of a request.
    "CREATE TABLE requests (
         id INTEGER PRIMARY KEY,
         at INTEGER NOT NULL,
         source TEXT NOT NULL CHECK (source IN ('app', 'playground')),
         side TEXT NOT NULL CHECK (side IN ('stt', 'tts')),
         model TEXT NOT NULL,
         route TEXT,
         service TEXT,
         answered_model TEXT,
         outcome TEXT NOT NULL,
         status INTEGER NOT NULL,
         latency_ms INTEGER NOT NULL,
         audio_seconds REAL,
         characters INTEGER,
         language TEXT,
         cost_usd REAL,
         price_as_of TEXT
     ) STRICT;
     CREATE INDEX requests_by_time ON requests (at);
     CREATE TABLE attempts (
         request_id INTEGER NOT NULL REFERENCES requests (id) ON DELETE CASCADE,
         position INTEGER NOT NULL,
         target TEXT NOT NULL,
         outcome TEXT NOT NULL,
         latency_ms INTEGER NOT NULL,
         provider_status INTEGER,
         PRIMARY KEY (request_id, position)
     ) STRICT, WITHOUT ROWID;",
    // 3: what the page knows of each key: never the key itself.
    "CREATE TABLE keys (
         reference TEXT PRIMARY KEY,
         service TEXT,
         added_at INTEGER,
         tested_at INTEGER,
         test TEXT CHECK (test IN ('works', 'rejected', 'unknown', 'not_offered')),
         note TEXT
     ) STRICT, WITHOUT ROWID;",
    // 4: the access keys of apps, each by the SHA-256 of the key, and the
    // key of each logged request. Numbers are never used again, so that a
    // logged request never names a later key.
    "CREATE TABLE access_keys (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         name TEXT NOT NULL,
         folded_name TEXT NOT NULL UNIQUE,
         hash BLOB NOT NULL UNIQUE CHECK (length(hash) = 32),
         last_four TEXT NOT NULL,
         created_at INTEGER NOT NULL,
         last_used_at INTEGER,
         enabled INTEGER NOT NULL CHECK (enabled IN (0, 1))
     ) STRICT;
     ALTER TABLE requests ADD COLUMN app_key INTEGER;
     ALTER TABLE requests ADD COLUMN app TEXT;",
    // 5: the models the last test of each key listed, and when it read them.
    // A side of `any` is a model whose list did not say its side.
    "ALTER TABLE keys ADD COLUMN models_read_at INTEGER;
     CREATE TABLE key_models (
         reference TEXT NOT NULL REFERENCES keys (reference) ON DELETE CASCADE,
         model TEXT NOT NULL,
         side TEXT NOT NULL CHECK (side IN ('stt', 'tts', 'any')),
         voices TEXT NOT NULL,
         PRIMARY KEY (reference, model, side)
     ) STRICT, WITHOUT ROWID;",
    // 6: how each estimate was made, and the rupees to a dollar it was
    // converted at when its price was in rupees.
    "ALTER TABLE requests ADD COLUMN cost_basis TEXT
         CHECK (cost_basis IN ('length', 'tokens', 'tokens_from_length'));
     ALTER TABLE requests ADD COLUMN inr_per_usd REAL;",
    // 7: whose price an estimate came from, what the provider billed, and
    // the calls whose billed cost is read from the provider: by the
    // provider entry, the place and the reference of the key that made
    // each, never the key. `billed_usd` is set once every call of the
    // request is billed; `billed` says where the reading stands.
    "ALTER TABLE requests ADD COLUMN price_from TEXT
         CHECK (price_from IN ('manifest', 'settings'));
     ALTER TABLE requests ADD COLUMN billed_usd REAL;
     ALTER TABLE requests ADD COLUMN billed TEXT
         CHECK (billed IN ('waiting', 'billed', 'unknown'));
     CREATE TABLE billed_calls (
         request_id INTEGER NOT NULL REFERENCES requests (id) ON DELETE CASCADE,
         position INTEGER NOT NULL,
         call TEXT NOT NULL,
         side TEXT NOT NULL CHECK (side IN ('stt', 'tts')),
         entry TEXT NOT NULL,
         credential INTEGER NOT NULL,
         reference TEXT NOT NULL,
         state TEXT NOT NULL CHECK (state IN ('waiting', 'billed', 'unknown')),
         usd REAL,
         looks INTEGER NOT NULL,
         next_at INTEGER,
         PRIMARY KEY (request_id, position)
     ) STRICT, WITHOUT ROWID;
     CREATE INDEX billed_calls_due ON billed_calls (next_at) WHERE state = 'waiting';
     ALTER TABLE keys ADD COLUMN billing TEXT CHECK (billing IN ('reads', 'refused'));",
];

/// The newest version of the tables this speakmux knows.
pub(crate) fn newest() -> i64 {
    // There are a handful of migrations, far fewer than `i64::MAX`.
    i64::try_from(MIGRATIONS.len()).unwrap_or(i64::MAX)
}

/// Brings the tables of `connection`, the file at `path`, to the newest
/// version.
pub(crate) fn run(connection: &Connection, path: &Path) -> Result<(), StoreError> {
    let found: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if found > newest() {
        return Err(StoreError::TooNew {
            path: path.to_owned(),
            found,
            known: newest(),
        });
    }
    for (version, migration) in (1..)
        .zip(MIGRATIONS)
        .skip_while(|(version, _)| *version <= found)
    {
        let sql = format!("BEGIN IMMEDIATE; {migration}; PRAGMA user_version = {version}; COMMIT;");
        if let Err(error) = connection.execute_batch(&sql) {
            // A failed migration leaves its transaction open; nothing of it
            // stays.
            let _ = connection.execute_batch("ROLLBACK");
            return Err(error.into());
        }
    }
    Ok(())
}
