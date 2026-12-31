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
    // 8: whether an answer was sent on while it was made, and the time to
    // its first sound.
    "ALTER TABLE requests ADD COLUMN streamed TEXT
         CHECK (streamed IN ('provider', 'pieces'));
     ALTER TABLE requests ADD COLUMN first_ms INTEGER;",
    // 9: what a provider that reports costs only by day billed each day: the
    // kind of the provider, the start of the day in UTC, the cost in US
    // dollars and when it was read. A later reading of a day replaces it.
    "CREATE TABLE daily_bills (
         kind TEXT NOT NULL,
         day INTEGER NOT NULL,
         usd REAL NOT NULL,
         read_at INTEGER NOT NULL,
         PRIMARY KEY (kind, day)
     ) STRICT, WITHOUT ROWID;",
    // 10: whether a request was a live transcription.
    "ALTER TABLE requests ADD COLUMN live INTEGER NOT NULL DEFAULT 0
         CHECK (live IN (0, 1));",
    // 11: which access keys may call a provider's own API, and those calls:
    // they are no speech requests, and have no cost that is known. No query,
    // header or body of one is kept.
    "ALTER TABLE access_keys ADD COLUMN pass_through INTEGER NOT NULL DEFAULT 0
         CHECK (pass_through IN (0, 1));
     CREATE TABLE passed_calls (
         id INTEGER PRIMARY KEY,
         at INTEGER NOT NULL,
         service TEXT NOT NULL,
         method TEXT NOT NULL,
         endpoint TEXT NOT NULL,
         status INTEGER NOT NULL,
         outcome TEXT NOT NULL,
         latency_ms INTEGER NOT NULL,
         bytes_in INTEGER NOT NULL,
         bytes_out INTEGER NOT NULL,
         app_key INTEGER,
         app TEXT
     ) STRICT;
     CREATE INDEX passed_calls_by_time ON passed_calls (at);",
    // 12: where the usage counts for the project stand, one row: since when
    // they are on, the report that waits, and the last one that arrived.
    "CREATE TABLE telemetry (
         one INTEGER PRIMARY KEY CHECK (one = 1),
         since INTEGER,
         week INTEGER,
         once TEXT,
         due_at INTEGER,
         sent_week INTEGER,
         sent_at INTEGER,
         sent TEXT
     ) STRICT;",
    // 13: the voices made from a recording of someone: the provider entry
    // that made each, its name, and what that provider needs to speak with
    // it. The recording is not kept.
    "CREATE TABLE cloned_voices (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         service TEXT NOT NULL,
         name TEXT NOT NULL,
         folded_name TEXT NOT NULL,
         print TEXT NOT NULL,
         created_at INTEGER NOT NULL,
         UNIQUE (service, folded_name)
     ) STRICT;",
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::Store;
    use crate::usage::{Call, Looked, UNKNOWN, WAITING};

    /// A file at `path` as a speakmux of version `version` left it, with
    /// `rows` in it.
    fn old_file(path: &Path, version: usize, rows: &str) {
        let connection = Connection::open(path).unwrap();
        for migration in &MIGRATIONS[..version] {
            connection.execute_batch(migration).unwrap();
        }
        connection.execute_batch(rows).unwrap();
        connection
            .pragma_update(None, "user_version", i64::try_from(version).unwrap())
            .unwrap();
    }

    fn count(path: &Path, table: &str) -> i64 {
        Connection::open(path)
            .unwrap()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    #[test]
    fn a_store_from_before_streams_keeps_its_rows_as_whole_answers() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("speakmux.db");
        old_file(
            &path,
            7,
            "INSERT INTO requests (id, at, source, side, model, outcome, status, latency_ms)
                 VALUES (3, 1000, 'app', 'tts', 'speak', 'ok', 200, 700);",
        );

        let store = Store::open(&path).unwrap();

        let (old, _) = store.request(3).unwrap().unwrap();
        assert_eq!(old.request.streamed, None);
        assert_eq!(old.request.first_ms, None);
        assert!(!old.request.live);
        assert_eq!(store.usage(0, 2_000, 0).unwrap().total.mean_latency_ms, 700);
    }

    #[test]
    fn a_key_from_before_pass_through_may_not_use_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("speakmux.db");
        old_file(
            &path,
            10,
            "INSERT INTO access_keys (id, name, folded_name, hash, last_four, created_at, enabled)
                 VALUES (4, 'App', 'app', zeroblob(32), 'abcd', 5, 1);",
        );

        let store = Store::open(&path).unwrap();

        assert!(!store.access_keys().unwrap()[0].pass_through);
        assert!(!store.access_key_hashes().unwrap()[0].pass_through);
        assert_eq!(count(&path, "passed_calls"), 0);
    }

    #[test]
    fn a_store_from_before_the_bills_keeps_its_rows_and_gains_them() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("speakmux.db");
        old_file(
            &path,
            6,
            "INSERT INTO admin VALUES (1, 'hash', 5);
             INSERT INTO keys (reference, service, added_at, test, tested_at)
                 VALUES ('env:DEEPGRAM_KEY', 'deepgram', 10, 'works', 20);
             INSERT INTO requests (id, at, source, side, model, route, service, answered_model,
                 outcome, status, latency_ms, audio_seconds, cost_usd, price_as_of, cost_basis)
                 VALUES (3, 1000, 'app', 'stt', 'listen', 'listen', 'deepgram', 'nova-3',
                 'ok', 200, 700, 60.0, 0.0043, '2026-12-20', 'length');
             INSERT INTO attempts VALUES (3, 0, 'deepgram/nova-3', 'ok', 690, NULL);",
        );

        let store = Store::open(&path).unwrap();

        assert_eq!(store.password().unwrap().as_deref(), Some("hash"));
        let key = store.key("env:DEEPGRAM_KEY").unwrap().unwrap();
        assert_eq!(key.service.as_deref(), Some("deepgram"));
        assert_eq!(key.reads_billing, None);
        let (old, attempts) = store.request(3).unwrap().unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(old.request.cost_usd, Some(0.0043));
        assert_eq!(old.request.price_from, None);
        assert_eq!(old.request.billed_usd, None);
        assert_eq!(old.request.billed, None);
        let total = store.usage(0, 2_000, 0).unwrap().total;
        assert_eq!((total.requests, total.billed, total.unpriced), (1, 0, 0));
        assert!((total.spent_usd - 0.0043).abs() < 1e-12);
        assert!(
            store.due_calls(u64::MAX, 50).unwrap().is_empty(),
            "a request from before has no call to read"
        );

        let mut entry = crate::usage::Entry {
            request: old.request,
            attempts,
            calls: vec![Call {
                call: "a-1".to_owned(),
                side: "stt".to_owned(),
                entry: "deepgram".to_owned(),
                credential: 0,
                reference: "env:DEEPGRAM_KEY".to_owned(),
                first_look_at: 1_320,
            }],
        };
        entry.request.at = 1_200;
        entry.request.price_from = Some("manifest".to_owned());
        store.record(&[entry]).unwrap();
        let due = store.due_calls(1_320, 50).unwrap();
        assert_eq!(due.len(), 1);
        let id = due[0].request_id;
        let billed = |store: &Store| store.request(id).unwrap().unwrap().0.request.billed;
        assert_eq!(billed(&store).as_deref(), Some(WAITING));
        store.call_looked(id, 0, Looked::Unknown).unwrap();
        assert_eq!(billed(&store).as_deref(), Some(UNKNOWN));
        store.key_reads_billing("env:DEEPGRAM_KEY", false).unwrap();
        assert_eq!(count(&path, "billed_calls"), 1);

        store.prune_usage(2_000).unwrap();

        assert_eq!(count(&path, "requests"), 0);
        assert_eq!(count(&path, "billed_calls"), 0, "removed with its request");
    }
}
