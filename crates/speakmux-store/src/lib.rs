//! The SQLite file of speakmux, `speakmux.db`: what the web page's admin
//! needs to keep between two runs of the gateway.
//!
//! [`Store::open`] opens the file, or makes it with access for its owner
//! only, and brings its tables up to date, one numbered migration at a
//! time. The file holds the admin password, as a hash made by the caller
//! ([`Store::password`], [`Store::set_password`]), the admin's sessions,
//! each by the hash of its identifier, never the identifier itself
//! ([`Store::create_session`], [`Store::session`]), and the usage log of
//! speech requests ([`usage`]), what the web page knows of each key,
//! never the key itself ([`Store::keys`]), and the access keys of apps,
//! each by its hash ([`Store::access_keys`]), and the voices made from a
//! recording, without the recording ([`Store::cloned_voices`]). The usage counts for the
//! project keep there where they stand ([`Store::telemetry`]).
//!
//! Every call is synchronous and may wait for the disk; an async caller
//! runs it on a blocking thread. One [`Store`] may be shared by many
//! threads: calls take turns on one connection.
//!
//! Times are whole seconds since 1970, given by the caller, so that a test
//! can set the clock.

mod access_keys;
pub mod bills;
mod cloned_voices;
mod keys;
mod migrations;
mod open;
pub mod passed;
mod sessions;
mod telemetry;
pub mod usage;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, OptionalExtension, params};

pub use access_keys::{
    ACCESS_KEY_HASH_BYTES, AccessKey, KeyChange, KeyHash, MAX_ACCESS_KEYS, NewAccessKey,
};
pub use cloned_voices::{ClonedVoice, MAX_CLONED_VOICES, NewClonedVoice, VoiceChange};
pub use keys::{KeyModels, KeyNote, ModelNote, Test};
pub use sessions::{SESSION_HASH_BYTES, Session, SessionLimits};
pub use telemetry::{Counts, NextReport, SentReport, TelemetryNote};

/// Why a call to the store failed.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The file could not be made or opened.
    #[error("the store `{path}` could not be opened: {source}")]
    Open {
        /// The path of the file.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },
    /// The file was written by a newer speakmux, whose tables this one does
    /// not know.
    #[error(
        "the store `{path}` was written by a newer speakmux (version {found} of its tables; this \
         one knows up to {known}); use that speakmux, or another `path` in `[store]`"
    )]
    TooNew {
        /// The path of the file.
        path: PathBuf,
        /// The version of the tables in the file.
        found: i64,
        /// The newest version this speakmux knows.
        known: i64,
    },
    /// SQLite refused a statement.
    #[error("the store failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// The open store. Calls take turns on one connection.
#[derive(Debug)]
pub struct Store {
    connection: Mutex<Connection>,
    path: PathBuf,
}

impl Store {
    /// Opens the file at `path`, or makes it with access for its owner only,
    /// in WAL mode with foreign keys on, and brings its tables up to date.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Open`] when the file cannot be made or opened
    /// (a missing folder, no permission, or a file that is not a database),
    /// [`StoreError::TooNew`] when a newer speakmux wrote it, and
    /// [`StoreError::Sqlite`] when a statement fails.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let connection = open::connect(path)?;
        migrations::run(&connection, path)?;
        Ok(Self {
            connection: Mutex::new(connection),
            path: path.to_owned(),
        })
    }

    /// The path the store was opened at.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The admin password's hash, as [`set_password`](Self::set_password)
    /// stored it, or `None` while no password is set.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn password(&self) -> Result<Option<String>, StoreError> {
        let found = self
            .connection()
            .query_row("SELECT password_hash FROM admin WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(found)
    }

    /// Stores `hash` as the admin password's hash at `now`, in place of any
    /// earlier one, and ends every session, so that whoever knew the old
    /// password is signed out.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails; then nothing
    /// is changed.
    pub fn set_password(&self, hash: &str, now: u64) -> Result<(), StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO admin (id, password_hash, changed_at) VALUES (1, ?1, ?2) \
             ON CONFLICT (id) DO UPDATE SET password_hash = ?1, changed_at = ?2",
            params![hash, seconds(now)],
        )?;
        transaction.execute("DELETE FROM sessions", [])?;
        transaction.commit()?;
        Ok(())
    }

    /// The connection, for one call. A thread that panicked while holding
    /// it left no half-done statement, because each call is one statement
    /// or one transaction, so the lock is taken all the same.
    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// `now` as SQLite stores a whole number. A time past the year 292 billion
/// is held at the largest one.
pub(crate) fn seconds(now: u64) -> i64 {
    i64::try_from(now).unwrap_or(i64::MAX)
}
