//! The access keys of apps: each kept by the SHA-256 of the key, never the
//! key itself, with its name, its last four characters, when it was made
//! and last used, and whether it is on.

use rusqlite::{OptionalExtension as _, Row, params};

use crate::{Store, StoreError, seconds};

/// The length of the hash of an access key, in bytes: a SHA-256.
pub const ACCESS_KEY_HASH_BYTES: usize = 32;

/// The most access keys the store keeps.
pub const MAX_ACCESS_KEYS: u32 = 100;

/// An access key, as the store keeps it: never the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessKey {
    /// Its number, never used again for another key.
    pub id: i64,
    /// The name of the app it is for.
    pub name: String,
    /// The last four characters of the key.
    pub last_four: String,
    /// When it was made.
    pub created_at: u64,
    /// When a request last used it, to the minute.
    pub last_used_at: Option<u64>,
    /// Whether a request may use it.
    pub on: bool,
    /// Whether a request with it may call a provider's own API.
    pub pass_through: bool,
}

/// What a request's key is checked against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyHash {
    /// The number of the access key.
    pub id: i64,
    /// Its SHA-256.
    pub hash: [u8; ACCESS_KEY_HASH_BYTES],
    /// Whether a request with it may call a provider's own API.
    pub pass_through: bool,
}

/// A key to keep.
#[derive(Debug, Clone, Copy)]
pub struct NewAccessKey<'a> {
    /// The name of the app it is for.
    pub name: &'a str,
    /// The SHA-256 of the key.
    pub hash: &'a [u8; ACCESS_KEY_HASH_BYTES],
    /// The last four characters of the key.
    pub last_four: &'a str,
    /// When it is made.
    pub now: u64,
}

/// What came of making or renaming a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyChange {
    /// It was made or renamed.
    Done(AccessKey),
    /// Another key has the name, without regard to case.
    NameTaken,
    /// The store already keeps [`MAX_ACCESS_KEYS`] keys.
    TooMany,
    /// No key has the number.
    NotFound,
}

/// The columns of a key, in the order [`access_key`] reads them.
const COLUMNS: &str = "id, name, last_four, created_at, last_used_at, enabled, pass_through";

impl Store {
    /// Keeps `key`, on, unless another key has its name or the store
    /// already keeps [`MAX_ACCESS_KEYS`] keys.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails, as it does
    /// for a hash already kept; then nothing is kept.
    pub fn create_access_key(&self, key: NewAccessKey<'_>) -> Result<KeyChange, StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let count: i64 =
            transaction.query_row("SELECT count(*) FROM access_keys", [], |row| row.get(0))?;
        if count >= i64::from(MAX_ACCESS_KEYS) {
            return Ok(KeyChange::TooMany);
        }
        if name_taken(&transaction, key.name, None)? {
            return Ok(KeyChange::NameTaken);
        }
        transaction.execute(
            "INSERT INTO access_keys (name, folded_name, hash, last_four, created_at, enabled) \
             VALUES (?1, ?2, ?3, ?4, ?5, 1)",
            params![
                key.name,
                folded(key.name),
                key.hash.as_slice(),
                key.last_four,
                seconds(key.now)
            ],
        )?;
        let id = transaction.last_insert_rowid();
        let made = one(&transaction, id)?;
        transaction.commit()?;
        Ok(made.map_or(KeyChange::NotFound, KeyChange::Done))
    }

    /// Every access key, the earliest made first.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn access_keys(&self) -> Result<Vec<AccessKey>, StoreError> {
        let connection = self.connection();
        let mut statement =
            connection.prepare(&format!("SELECT {COLUMNS} FROM access_keys ORDER BY id"))?;
        let keys = statement.query_map([], access_key)?;
        Ok(keys.collect::<Result<_, _>>()?)
    }

    /// The hash of every access key that is on, and what it may do.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn access_key_hashes(&self) -> Result<Vec<KeyHash>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(
            "SELECT id, hash, pass_through FROM access_keys WHERE enabled = 1 ORDER BY id",
        )?;
        let rows = statement.query_map([], |row| {
            let hash: Vec<u8> = row.get(1)?;
            Ok((row.get(0)?, hash, row.get::<_, i64>(2)? == 1))
        })?;
        let mut found = Vec::new();
        for row in rows {
            let (id, hash, pass_through) = row?;
            // The table holds hashes of 32 bytes only.
            if let Ok(hash) = <[u8; ACCESS_KEY_HASH_BYTES]>::try_from(hash) {
                found.push(KeyHash {
                    id,
                    hash,
                    pass_through,
                });
            }
        }
        Ok(found)
    }

    /// Gives the key numbered `id` the name `name`, unless another key has
    /// it.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails.
    pub fn rename_access_key(&self, id: i64, name: &str) -> Result<KeyChange, StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        if name_taken(&transaction, name, Some(id))? {
            return Ok(KeyChange::NameTaken);
        }
        transaction.execute(
            "UPDATE access_keys SET name = ?2, folded_name = ?3 WHERE id = ?1",
            params![id, name, folded(name)],
        )?;
        let renamed = one(&transaction, id)?;
        transaction.commit()?;
        Ok(renamed.map_or(KeyChange::NotFound, KeyChange::Done))
    }

    /// Turns the key numbered `id` on or off, and gives it as it is now,
    /// or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails.
    pub fn switch_access_key(&self, id: i64, on: bool) -> Result<Option<AccessKey>, StoreError> {
        let connection = self.connection();
        connection.execute(
            "UPDATE access_keys SET enabled = ?2 WHERE id = ?1",
            params![id, i64::from(on)],
        )?;
        one(&connection, id)
    }

    /// Says whether a request with the key numbered `id` may call a
    /// provider's own API, and gives the key as it is now, or `None` when
    /// there is none.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails.
    pub fn let_access_key_pass(
        &self,
        id: i64,
        pass_through: bool,
    ) -> Result<Option<AccessKey>, StoreError> {
        let connection = self.connection();
        connection.execute(
            "UPDATE access_keys SET pass_through = ?2 WHERE id = ?1",
            params![id, i64::from(pass_through)],
        )?;
        one(&connection, id)
    }

    /// Deletes the key numbered `id`, and gives whether there was one. The
    /// requests it made keep the name it had.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails; then nothing
    /// is changed.
    pub fn delete_access_key(&self, id: i64) -> Result<bool, StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let name: Option<String> = transaction
            .query_row(
                "SELECT name FROM access_keys WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(name) = name else {
            return Ok(false);
        };
        transaction.execute(
            "UPDATE requests SET app = ?2 WHERE app_key = ?1",
            params![id, name],
        )?;
        transaction.execute(
            "UPDATE passed_calls SET app = ?2 WHERE app_key = ?1",
            params![id, name],
        )?;
        transaction.execute("DELETE FROM access_keys WHERE id = ?1", params![id])?;
        transaction.commit()?;
        Ok(true)
    }

    /// Notes that a request used the key numbered `id` at `now`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn access_key_used(&self, id: i64, now: u64) -> Result<(), StoreError> {
        self.connection().execute(
            "UPDATE access_keys SET last_used_at = ?2 WHERE id = ?1",
            params![id, seconds(now)],
        )?;
        Ok(())
    }
}

/// `name` as names are compared: without regard to case.
fn folded(name: &str) -> String {
    name.to_lowercase()
}

/// Whether a key other than `except` has `name`, without regard to case.
fn name_taken(
    connection: &rusqlite::Connection,
    name: &str,
    except: Option<i64>,
) -> Result<bool, StoreError> {
    let taken = connection
        .query_row(
            "SELECT 1 FROM access_keys WHERE folded_name = ?1 AND id IS NOT ?2",
            params![folded(name), except],
            |_| Ok(()),
        )
        .optional()?;
    Ok(taken.is_some())
}

/// The key numbered `id`, or `None`.
fn one(connection: &rusqlite::Connection, id: i64) -> Result<Option<AccessKey>, StoreError> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM access_keys WHERE id = ?1"),
            params![id],
            access_key,
        )
        .optional()?)
}

/// A key read with [`COLUMNS`].
fn access_key(row: &Row<'_>) -> rusqlite::Result<AccessKey> {
    let whole = |value: i64| u64::try_from(value).unwrap_or(0);
    Ok(AccessKey {
        id: row.get(0)?,
        name: row.get(1)?,
        last_four: row.get(2)?,
        created_at: whole(row.get(3)?),
        last_used_at: row.get::<_, Option<i64>>(4)?.map(whole),
        on: row.get::<_, i64>(5)? == 1,
        pass_through: row.get::<_, i64>(6)? == 1,
    })
}
