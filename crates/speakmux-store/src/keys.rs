//! What the web page knows of each key a configuration refers to: the
//! service it was added to and when, and its last test. Never the key
//! itself: a key is named by its reference, `env:NAME` or `secret:NAME`.

use rusqlite::{OptionalExtension as _, params};

use crate::{Store, StoreError, seconds};

/// The outcome of a test of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Test {
    /// The provider accepted it.
    Works,
    /// The provider rejected it.
    Rejected,
    /// The test could not tell.
    Unknown,
    /// The provider has no test that costs nothing.
    NotOffered,
}

impl Test {
    /// Its name in the store and the API.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Works => "works",
            Self::Rejected => "rejected",
            Self::Unknown => "unknown",
            Self::NotOffered => "not_offered",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "works" => Self::Works,
            "rejected" => Self::Rejected,
            "unknown" => Self::Unknown,
            "not_offered" => Self::NotOffered,
            _ => return None,
        })
    }
}

/// What the store knows of one key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyNote {
    /// The reference, `env:NAME` or `secret:NAME`.
    pub reference: String,
    /// The service it was added to on the page, when it was.
    pub service: Option<String>,
    /// When it was added on the page.
    pub added_at: Option<u64>,
    /// Its last test: when, the outcome and the provider's message.
    pub tested: Option<(u64, Test, Option<String>)>,
}

impl Store {
    /// Notes that `reference` was added to `service` at `now`. A test it
    /// had stays.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the statement fails.
    pub fn key_added(&self, reference: &str, service: &str, now: u64) -> Result<(), StoreError> {
        self.connection().execute(
            "INSERT INTO keys (reference, service, added_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT (reference) DO UPDATE SET service = ?2, added_at = ?3",
            params![reference, service, seconds(now)],
        )?;
        Ok(())
    }

    /// Notes the outcome of a test of `reference` at `now`, with the
    /// provider's message.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the statement fails.
    pub fn key_tested(
        &self,
        reference: &str,
        test: Test,
        note: Option<&str>,
        now: u64,
    ) -> Result<(), StoreError> {
        self.connection().execute(
            "INSERT INTO keys (reference, tested_at, test, note) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (reference) DO UPDATE SET tested_at = ?2, test = ?3, note = ?4",
            params![reference, seconds(now), test.name(), note],
        )?;
        Ok(())
    }

    /// Forgets `reference`.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the statement fails.
    pub fn forget_key(&self, reference: &str) -> Result<(), StoreError> {
        self.connection()
            .execute("DELETE FROM keys WHERE reference = ?1", params![reference])?;
        Ok(())
    }

    /// What the store knows of `reference`.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the statement fails.
    pub fn key(&self, reference: &str) -> Result<Option<KeyNote>, StoreError> {
        let found = self
            .connection()
            .query_row(
                "SELECT reference, service, added_at, tested_at, test, note FROM keys \
                 WHERE reference = ?1",
                params![reference],
                note,
            )
            .optional()?;
        Ok(found)
    }

    /// Every key the store knows, by reference.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the statement fails.
    pub fn keys(&self) -> Result<Vec<KeyNote>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(
            "SELECT reference, service, added_at, tested_at, test, note FROM keys \
             ORDER BY reference",
        )?;
        let notes = statement
            .query_map([], note)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(notes)
    }
}

fn note(row: &rusqlite::Row<'_>) -> rusqlite::Result<KeyNote> {
    let whole = |at: Option<i64>| at.map(|at| at.max(0).cast_unsigned());
    let tested_at: Option<i64> = row.get(3)?;
    let test: Option<String> = row.get(4)?;
    let tested = match (whole(tested_at), test.as_deref().and_then(Test::from_name)) {
        (Some(at), Some(test)) => Some((at, test, row.get(5)?)),
        _ => None,
    };
    Ok(KeyNote {
        reference: row.get(0)?,
        service: row.get(1)?,
        added_at: whole(row.get(2)?),
        tested,
    })
}
