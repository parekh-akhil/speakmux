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
