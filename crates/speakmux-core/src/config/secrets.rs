//! The secrets file: the keys entered on the web page, kept out of the
//! configuration so that `config.toml` can be shared. A configuration
//! refers to one as `secret:NAME`.
//!
//! The file holds one `NAME = "value"` line per key. The gateway writes it;
//! on Unix it is created with mode `0600`, and a file that others can read
//! is refused ([`SecretsFile::read`]). No message of this module holds a
//! value.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use super::secret::{SecretSource, is_variable_name};

/// The name of the secrets file, next to the configuration file.
pub const SECRETS_FILE: &str = "secrets.toml";

/// The first lines of a secrets file the gateway writes.
const HEADER: &str = "# Keys entered on the speakmux web page, referred to in config.toml as\n\
                      # `secret:NAME`. Keep this file private: only its owner may read it.\n";

/// The keys of a secrets file by name. Its `Debug` output names the keys
/// and shows no value.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SecretsFile {
    values: BTreeMap<String, String>,
}

/// Why a secrets file could not be read or written. No message holds a
/// value.
#[derive(Debug, thiserror::Error)]
pub enum SecretsError {
    /// The file exists and could not be read.
    #[error("{path}: the secrets file could not be read: {source}")]
    Read {
        /// The path of the file.
        path: String,
        /// What the operating system said.
        source: std::io::Error,
    },
    /// Others than its owner may read or change the file.
    #[error(
        "{path}: the secrets file may be read or changed by others than its owner (mode \
         {mode:03o}), so the server could not start: run `chmod 600 {path}`"
    )]
    Open {
        /// The path of the file.
        path: String,
        /// Its permission bits.
        mode: u32,
    },
    /// A line is not `NAME = "value"`.
    #[error(
        "{path}:{line}: each line of the secrets file must be `NAME = \"value\"`, NAME being \
         letters, digits and `_`, not starting with a digit; this line is not, and is not shown \
         because it may hold a key"
    )]
    Syntax {
        /// The path of the file.
        path: String,
        /// The line, from 1.
        line: usize,
    },
    /// The file could not be written.
    #[error("{path}: the secrets file could not be written: {source}")]
    Write {
        /// The path of the file.
        path: String,
        /// What the operating system said.
        source: std::io::Error,
    },
}

impl SecretsFile {
    /// Reads the secrets file at `path`. A file that does not exist is an
    /// empty one.
    ///
    /// # Errors
    ///
    /// [`SecretsError::Open`] on Unix when the group or others have any
    /// permission on the file, [`SecretsError::Read`] when it cannot be
    /// read, and [`SecretsError::Syntax`] when a line is not `NAME =
    /// "value"`.
    pub fn read(path: &Path) -> Result<Self, SecretsError> {
        let shown = path.display().to_string();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(source) => {
                return Err(SecretsError::Read {
                    path: shown,
                    source,
                });
            }
        };
        check_permissions(path, &shown)?;
        Self::parse(&text).map_err(|line| SecretsError::Syntax { path: shown, line })
    }

    /// Reads the text of a secrets file.
    ///
    /// # Errors
    ///
    /// The line, from 1, of the first thing that is not `NAME = "value"`.
    pub fn parse(text: &str) -> Result<Self, usize> {
        let table: toml::Table = text.parse().map_err(|error: toml::de::Error| {
            error.span().map_or(1, |span| line_of(text, span.start))
        })?;
        let mut values = BTreeMap::new();
        for (name, value) in table {
            let place = text.find(&name).map_or(1, |at| line_of(text, at));
            match value {
                toml::Value::String(value) if is_variable_name(&name) => {
                    values.insert(name, value);
                }
                _ => return Err(place),
            }
        }
        Ok(Self { values })
    }

    /// The text of the file, as [`write`](Self::write) writes it.
    #[must_use]
    pub fn text(&self) -> String {
        let lines: String = self
            .values
            .iter()
            .map(|(name, value)| format!("{name} = {}\n", toml::Value::String(value.clone())))
            .collect();
        format!("{HEADER}{lines}")
    }

    /// Writes the file at `path` at once: to a temporary file next to it,
    /// which only its owner may read on Unix, then renamed over it.
    ///
    /// # Errors
    ///
    /// [`SecretsError::Write`] when it cannot be written.
    pub fn write(&self, path: &Path) -> Result<(), SecretsError> {
        let shown = path.display().to_string();
        write_private(path, self.text().as_bytes()).map_err(|source| SecretsError::Write {
            path: shown,
            source,
        })
    }

    /// The value of the key `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    /// Whether the file has the key `name`.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// The names of the keys, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// The last four characters of the key `name`, which a page may show to
    /// tell keys apart. `None` for a key of fewer than 12 characters, which
    /// would give too much of it away, and for one the file does not have.
    #[must_use]
    pub fn last_four(&self, name: &str) -> Option<String> {
        last_four(self.get(name)?)
    }

    /// Sets the key `name` to `value`.
    pub fn set(&mut self, name: &str, value: &str) {
        self.values.insert(name.to_owned(), value.trim().to_owned());
    }

    /// Removes the key `name`; whether it was there.
    pub fn remove(&mut self, name: &str) -> bool {
        self.values.remove(name).is_some()
    }
}

impl fmt::Debug for SecretsFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.values.keys()).finish()
    }
}

/// The last four characters of `value`, or `None` when it has fewer than 12.
#[must_use]
pub fn last_four(value: &str) -> Option<String> {
    let value = value.trim();
    let count = value.chars().count();
    (count >= 12).then(|| value.chars().skip(count - 4).collect())
}

/// The environment of `env` with the keys of `secrets`: what `serve` and
/// `check-config` resolve references with.
#[derive(Clone, Copy)]
pub struct WithSecrets<'a> {
    /// Where `env:NAME` is read.
    pub env: &'a dyn SecretSource,
    /// Where `secret:NAME` is read.
    pub secrets: &'a SecretsFile,
}

impl SecretSource for WithSecrets<'_> {
    fn get(&self, name: &str) -> Option<String> {
        self.env.get(name)
    }

    fn secret(&self, name: &str) -> Option<String> {
        self.secrets.get(name).map(str::to_owned)
    }
}

impl fmt::Debug for WithSecrets<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WithSecrets")
            .field("secrets", self.secrets)
            .finish_non_exhaustive()
    }
}

/// The line, from 1, of the byte `at` of `text`.
fn line_of(text: &str, at: usize) -> usize {
    text.get(..at)
        .map_or(1, |before| before.matches('\n').count() + 1)
}

/// Refuses a file that others than its owner may read or change.
#[cfg(unix)]
fn check_permissions(path: &Path, shown: &str) -> Result<(), SecretsError> {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = std::fs::metadata(path)
        .map_err(|source| SecretsError::Read {
            path: shown.to_owned(),
            source,
        })?
        .permissions()
        .mode()
        & 0o777;
    if mode & 0o077 == 0 {
        Ok(())
    } else {
        Err(SecretsError::Open {
            path: shown.to_owned(),
            mode,
        })
    }
}

/// On other systems the file is not checked: it is kept in the user's own
/// folder.
#[cfg(not(unix))]
fn check_permissions(_path: &Path, _shown: &str) -> Result<(), SecretsError> {
    Ok(())
}

/// Writes `bytes` to `path` through a temporary file in the same folder,
/// which only its owner may read on Unix, renamed over `path`. On other
/// systems its access is that of the folder.
///
/// # Errors
///
/// What the operating system says when it cannot be written.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let folder = folder_of(path);
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    persist(file, path)
}

/// How long [`persist`] tries again.
const BUSY: Duration = Duration::from_secs(2);

/// Renames `file` over `path`.
///
/// Windows refuses that while another program has the file at `path` open,
/// also only to read it, such as a `speakmux status` that looks for the note
/// of a gateway while the gateway writes it. Such a look takes a moment, so
/// the renaming is tried again for a while.
///
/// # Errors
///
/// What the operating system says when it cannot be done.
pub(super) fn persist(mut file: tempfile::NamedTempFile, path: &Path) -> std::io::Result<()> {
    let until = Instant::now() + BUSY;
    loop {
        let refused = match file.persist(path) {
            Ok(_) => return Ok(()),
            Err(refused) => refused,
        };
        let busy = cfg!(windows) && refused.error.kind() == std::io::ErrorKind::PermissionDenied;
        if !busy || Instant::now() >= until {
            return Err(refused.error);
        }
        file = refused.file;
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The folder of `path`, `.` for a bare file name.
#[must_use]
pub fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}
