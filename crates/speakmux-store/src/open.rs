//! Making and opening the file.

use std::fs::OpenOptions;
use std::io;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use crate::StoreError;

/// How long a call waits for another process that holds the file, in
/// milliseconds, before it fails.
const BUSY_TIMEOUT_MS: u64 = 5_000;

/// Opens `path`, after making it with access for its owner only when it does
/// not exist, and sets WAL mode, foreign keys and the busy timeout. The
/// first read checks that the file is a database.
pub(crate) fn connect(path: &Path) -> Result<Connection, StoreError> {
    let failed = |source: io::Error| StoreError::Open {
        path: path.to_owned(),
        source,
    };
    make(path).map_err(failed)?;
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(path, flags).map_err(|error| failed(io(error)))?;
    connection
        .busy_timeout(std::time::Duration::from_millis(BUSY_TIMEOUT_MS))
        .map_err(|error| failed(io(error)))?;
    connection
        .pragma_update(None, "journal_mode", "WAL")
        .map_err(|error| failed(io(error)))?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(connection)
}

/// Makes `path` as an empty file, readable and writable by its owner only,
/// when it does not exist. SQLite gives the files it adds next to it (the
/// write-ahead log) the same access.
fn make(path: &Path) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map(drop)
}

/// A SQLite error as an I/O error, for the message of [`StoreError::Open`].
fn io(error: rusqlite::Error) -> io::Error {
    io::Error::other(error.to_string())
}
