//! The admin's sessions, each kept by the hash of its identifier.

use rusqlite::{OptionalExtension, params};

use crate::{Store, StoreError, seconds};

/// The length of the hash of a session identifier, in bytes: a SHA-256.
pub const SESSION_HASH_BYTES: usize = 32;

/// How long a session lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionLimits {
    /// The seconds a session may go unused before it ends.
    pub idle: u64,
    /// The seconds a session lasts from its start, however much it is used.
    pub absolute: u64,
}

/// A session that is still running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session {
    /// When it started.
    pub created_at: u64,
    /// When it was last used, before this use.
    pub last_seen_at: u64,
}

impl Store {
    /// Starts a session at `now`, kept by `hash`, the hash of its
    /// identifier.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails, as it does
    /// for a hash already kept.
    pub fn create_session(
        &self,
        hash: &[u8; SESSION_HASH_BYTES],
        now: u64,
    ) -> Result<(), StoreError> {
        self.connection().execute(
            "INSERT INTO sessions (id_hash, created_at, last_seen_at) VALUES (?1, ?2, ?2)",
            params![hash.as_slice(), seconds(now)],
        )?;
        Ok(())
    }

    /// The session kept by `hash` when it is still running at `now` under
    /// `limits`; it is then marked as used at `now`. A session past a limit
    /// is deleted and gives `None`, as an unknown hash does.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails.
    pub fn session(
        &self,
        hash: &[u8; SESSION_HASH_BYTES],
        now: u64,
        limits: SessionLimits,
    ) -> Result<Option<Session>, StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let found: Option<(i64, i64)> = transaction
            .query_row(
                "SELECT created_at, last_seen_at FROM sessions WHERE id_hash = ?1",
                params![hash.as_slice()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((created_at, last_seen_at)) = found else {
            return Ok(None);
        };
        let session = Session {
            created_at: u64::try_from(created_at).unwrap_or(0),
            last_seen_at: u64::try_from(last_seen_at).unwrap_or(0),
        };
        let running = now.saturating_sub(session.last_seen_at) < limits.idle
            && now.saturating_sub(session.created_at) < limits.absolute;
        if running {
            transaction.execute(
                "UPDATE sessions SET last_seen_at = ?2 WHERE id_hash = ?1",
                params![hash.as_slice(), seconds(now)],
            )?;
        } else {
            transaction.execute(
                "DELETE FROM sessions WHERE id_hash = ?1",
                params![hash.as_slice()],
            )?;
        }
        transaction.commit()?;
        Ok(running.then_some(session))
    }

    /// Ends the session kept by `hash`. Nothing happens when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn delete_session(&self, hash: &[u8; SESSION_HASH_BYTES]) -> Result<(), StoreError> {
        self.connection().execute(
            "DELETE FROM sessions WHERE id_hash = ?1",
            params![hash.as_slice()],
        )?;
        Ok(())
    }

    /// Deletes every session past a limit at `now`, and says how many.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn prune_sessions(&self, now: u64, limits: SessionLimits) -> Result<usize, StoreError> {
        let idle_since = seconds(now.saturating_sub(limits.idle));
        let created_since = seconds(now.saturating_sub(limits.absolute));
        let deleted = self.connection().execute(
            "DELETE FROM sessions WHERE last_seen_at <= ?1 OR created_at <= ?2",
            params![idle_since, created_since],
        )?;
        Ok(deleted)
    }

    /// The number of sessions kept, running or not yet pruned.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn session_count(&self) -> Result<usize, StoreError> {
        let count: i64 =
            self.connection()
                .query_row("SELECT count(*) FROM sessions", [], |row| row.get(0))?;
        Ok(usize::try_from(count).unwrap_or(0))
    }
}
