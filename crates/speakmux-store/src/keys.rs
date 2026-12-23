//! What the web page knows of each key a configuration refers to: the
//! service it was added to and when, its last test and the models that test
//! listed. Never the key itself: a key is named by its reference,
//! `env:NAME` or `secret:NAME`.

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
    /// The models its last test listed, when that test read a list.
    pub models: Option<KeyModels>,
    /// Whether the provider let it read what it billed, the last time the
    /// gateway asked: `Some(true)` when it did, `Some(false)` when it
    /// refused; `None` when it was never asked.
    pub reads_billing: Option<bool>,
}

/// The models a test of a key listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyModels {
    /// When the list was read.
    pub read_at: u64,
    /// The models, by id, then side.
    pub models: Vec<ModelNote>,
}

/// One model a test of a key listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelNote {
    /// The model.
    pub id: String,
    /// `stt` or `tts`; `None` when the list did not say.
    pub side: Option<String>,
    /// The voices listed under it, when its list lists voices.
    pub voices: Vec<String>,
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

    /// Keeps `models`, the list a test of `reference` read at `read_at`, in
    /// place of the list it had; `None` forgets the list, for a test that
    /// read none. The key must have been tested ([`Self::key_tested`]).
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when a statement fails, among them for a side
    /// other than `stt` and `tts` and for a key the store does not know.
    pub fn key_models(
        &self,
        reference: &str,
        models: Option<(u64, &[ModelNote])>,
    ) -> Result<(), StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM key_models WHERE reference = ?1",
            params![reference],
        )?;
        let read_at = models.map(|(read_at, _)| seconds(read_at));
        transaction.execute(
            "UPDATE keys SET models_read_at = ?2 WHERE reference = ?1",
            params![reference, read_at],
        )?;
        if let Some((_, models)) = models {
            let mut insert = transaction.prepare(
                "INSERT OR IGNORE INTO key_models (reference, model, side, voices) \
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for model in models {
                insert.execute(params![
                    reference,
                    model.id,
                    model.side.as_deref().unwrap_or("any"),
                    model.voices.join("\n"),
                ])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Notes whether the provider let `reference` read what it billed.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the statement fails.
    pub fn key_reads_billing(&self, reference: &str, reads: bool) -> Result<(), StoreError> {
        self.connection().execute(
            "INSERT INTO keys (reference, billing) VALUES (?1, ?2) \
             ON CONFLICT (reference) DO UPDATE SET billing = ?2",
            params![reference, if reads { "reads" } else { "refused" }],
        )?;
        Ok(())
    }

    /// Forgets `reference`.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the statement fails.
    pub fn forget_key(&self, reference: &str) -> Result<(), StoreError> {
        let connection = self.connection();
        connection.execute(
            "DELETE FROM key_models WHERE reference = ?1",
            params![reference],
        )?;
        connection.execute("DELETE FROM keys WHERE reference = ?1", params![reference])?;
        Ok(())
    }

    /// What the store knows of `reference`.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the statement fails.
    pub fn key(&self, reference: &str) -> Result<Option<KeyNote>, StoreError> {
        let connection = self.connection();
        let found = connection
            .query_row(
                "SELECT reference, service, added_at, tested_at, test, note, models_read_at, \
                 billing FROM keys WHERE reference = ?1",
                params![reference],
                note,
            )
            .optional()?;
        match found {
            Some(mut found) => {
                with_models(&connection, &mut found)?;
                Ok(Some(found))
            }
            None => Ok(None),
        }
    }

    /// Every key the store knows, by reference.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the statement fails.
    pub fn keys(&self) -> Result<Vec<KeyNote>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(
            "SELECT reference, service, added_at, tested_at, test, note, models_read_at, billing \
             FROM keys ORDER BY reference",
        )?;
        let mut notes = statement
            .query_map([], note)?
            .collect::<Result<Vec<_>, _>>()?;
        for found in &mut notes {
            with_models(&connection, found)?;
        }
        Ok(notes)
    }
}

/// Fills in the models of `found`, whose list was read when `models` holds
/// its time with no models yet.
fn with_models(connection: &rusqlite::Connection, found: &mut KeyNote) -> rusqlite::Result<()> {
    let Some(listed) = &mut found.models else {
        return Ok(());
    };
    let mut statement = connection.prepare_cached(
        "SELECT model, side, voices FROM key_models WHERE reference = ?1 \
         ORDER BY model, side",
    )?;
    listed.models = statement
        .query_map(params![found.reference], |row| {
            let side: String = row.get(1)?;
            let voices: String = row.get(2)?;
            Ok(ModelNote {
                id: row.get(0)?,
                side: (side != "any").then_some(side),
                voices: voices
                    .split('\n')
                    .filter(|voice| !voice.is_empty())
                    .map(str::to_owned)
                    .collect(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(())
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
        models: whole(row.get(6)?).map(|read_at| KeyModels {
            read_at,
            models: Vec::new(),
        }),
        reads_billing: row
            .get::<_, Option<String>>(7)?
            .map(|billing| billing == "reads"),
    })
}
