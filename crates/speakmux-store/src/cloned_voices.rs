//! The voices made from a recording of someone: each with the provider entry
//! that made it, its name, and what that provider needs to speak with it. The
//! recording is never here.

use std::fmt;

use rusqlite::{Connection, OptionalExtension as _, Row, params};

use crate::{Store, StoreError, seconds};

/// The most cloned voices the store keeps.
pub const MAX_CLONED_VOICES: u32 = 100;

/// A voice made from a recording. Its `Debug` output leaves out the print.
#[derive(Clone, PartialEq, Eq)]
pub struct ClonedVoice {
    /// Its number, never used again for another voice.
    pub id: i64,
    /// The provider entry that made it.
    pub service: String,
    /// Its name.
    pub name: String,
    /// What the provider needs to speak with it: personal data, for whoever
    /// has it can speak with the person's voice.
    pub print: String,
    /// When it was made, after whoever made it said that the speaker agreed.
    pub created_at: u64,
}

impl fmt::Debug for ClonedVoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClonedVoice")
            .field("id", &self.id)
            .field("service", &self.service)
            .field("name", &self.name)
            .field("created_at", &self.created_at)
            .finish_non_exhaustive()
    }
}

/// A voice to keep.
#[derive(Clone, Copy)]
pub struct NewClonedVoice<'a> {
    /// The provider entry that made it.
    pub service: &'a str,
    /// Its name.
    pub name: &'a str,
    /// What the provider needs to speak with it.
    pub print: &'a str,
    /// When it is made.
    pub now: u64,
}

/// What came of keeping a voice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceChange {
    /// It is kept.
    Done(ClonedVoice),
    /// Another voice of the entry has the name, without regard to case.
    NameTaken,
    /// The store already keeps [`MAX_CLONED_VOICES`] voices.
    TooMany,
}

/// The columns of a voice, in the order [`voice`] reads them.
const COLUMNS: &str = "id, service, name, print, created_at";

impl Store {
    /// Whether a voice called `name` could be kept for the entry `service`
    /// now: what stands in its way, or `None`. To be asked
    /// before a provider is paid to make one.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails.
    pub fn no_room_for_voice(
        &self,
        service: &str,
        name: &str,
    ) -> Result<Option<VoiceChange>, StoreError> {
        refusal(&self.connection(), service, name)
    }

    /// Keeps `voice`, unless its entry has another of that name or the store
    /// already keeps [`MAX_CLONED_VOICES`].
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails; then nothing
    /// is kept.
    pub fn keep_cloned_voice(&self, voice: NewClonedVoice<'_>) -> Result<VoiceChange, StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        if let Some(refusal) = refusal(&transaction, voice.service, voice.name)? {
            return Ok(refusal);
        }
        transaction.execute(
            "INSERT INTO cloned_voices (service, name, folded_name, print, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                voice.service,
                voice.name,
                voice.name.to_lowercase(),
                voice.print,
                seconds(voice.now)
            ],
        )?;
        let id = transaction.last_insert_rowid();
        transaction.commit()?;
        Ok(VoiceChange::Done(ClonedVoice {
            id,
            service: voice.service.to_owned(),
            name: voice.name.to_owned(),
            print: voice.print.to_owned(),
            created_at: voice.now,
        }))
    }

    /// Every cloned voice, the earliest made first.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the statement fails.
    pub fn cloned_voices(&self) -> Result<Vec<ClonedVoice>, StoreError> {
        let connection = self.connection();
        let mut statement =
            connection.prepare(&format!("SELECT {COLUMNS} FROM cloned_voices ORDER BY id"))?;
        let voices = statement.query_map([], voice)?;
        Ok(voices.collect::<Result<_, _>>()?)
    }

    /// Deletes the voice numbered `id`, and gives whether there was one. Its
    /// place in the file is written over, and the write-ahead log, which held
    /// it too, is emptied; while another program reads the file, the log
    /// keeps it until the next time it is emptied.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when a statement fails.
    pub fn delete_cloned_voice(&self, id: i64) -> Result<bool, StoreError> {
        let connection = self.connection();
        connection.pragma_update(None, "secure_delete", true)?;
        let deleted = connection.execute("DELETE FROM cloned_voices WHERE id = ?1", params![id]);
        connection.pragma_update(None, "secure_delete", false)?;
        let deleted = deleted? > 0;
        if deleted {
            connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        }
        Ok(deleted)
    }
}

/// Why a voice called `name` cannot be kept for `service`, or `None`.
fn refusal(
    connection: &Connection,
    service: &str,
    name: &str,
) -> Result<Option<VoiceChange>, StoreError> {
    let taken = connection
        .query_row(
            "SELECT 1 FROM cloned_voices WHERE service = ?1 AND folded_name = ?2",
            params![service, name.to_lowercase()],
            |_| Ok(()),
        )
        .optional()?;
    if taken.is_some() {
        return Ok(Some(VoiceChange::NameTaken));
    }
    let count: i64 =
        connection.query_row("SELECT count(*) FROM cloned_voices", [], |row| row.get(0))?;
    Ok((count >= i64::from(MAX_CLONED_VOICES)).then_some(VoiceChange::TooMany))
}

/// A voice read with [`COLUMNS`].
fn voice(row: &Row<'_>) -> rusqlite::Result<ClonedVoice> {
    Ok(ClonedVoice {
        id: row.get(0)?,
        service: row.get(1)?,
        name: row.get(2)?,
        print: row.get(3)?,
        created_at: u64::try_from(row.get::<_, i64>(4)?).unwrap_or(0),
    })
}
