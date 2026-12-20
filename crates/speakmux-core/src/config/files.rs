//! The files of a configuration that the web page changes: the
//! configuration itself, the secrets file next to it and the folder of
//! backups. A write names the version of the configuration it started
//! from, and is refused when the file has another, so that a hand edit is
//! never overwritten.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::secrets::{SECRETS_FILE, SecretsError, SecretsFile, folder_of, write_private};

/// The folder of backups, next to the configuration file.
pub const BACKUPS: &str = "backups";

/// How many backups are kept.
pub const KEPT_BACKUPS: usize = 10;

/// The version of a configuration's text: the SHA-256 of its bytes, in
/// lowercase hex.
#[must_use]
pub fn version(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            // Writing to a String does not fail.
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// The configuration file at a path, with its secrets file and backups
/// next to it.
#[derive(Debug, Clone)]
pub struct ConfigFiles {
    config: PathBuf,
}

/// The text of a configuration file and its [`version`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Current {
    /// The text.
    pub text: String,
    /// Its version.
    pub version: String,
}

/// A backup of the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    /// Where it is.
    pub path: PathBuf,
    /// Its text.
    pub text: String,
}

/// Why a file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FilesError {
    /// The configuration file has changed since the version a write
    /// started from.
    #[error(
        "{path} has changed since the page read it; reload it from the file, then make the \
         change again"
    )]
    Changed {
        /// The configuration file.
        path: String,
        /// Its version now.
        version: String,
    },
    /// There is no backup to go back to.
    #[error("there is no earlier version of {path} to go back to")]
    NoBackup {
        /// The configuration file.
        path: String,
    },
    /// The secrets file could not be read or written.
    #[error(transparent)]
    Secrets(#[from] SecretsError),
    /// A file could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: String,
        /// What the operating system said.
        source: std::io::Error,
    },
}

impl ConfigFiles {
    /// The configuration file at `config`.
    #[must_use]
    pub fn at(config: impl Into<PathBuf>) -> Self {
        Self {
            config: config.into(),
        }
    }

    /// The configuration file.
    #[must_use]
    pub fn config(&self) -> &Path {
        &self.config
    }

    /// The secrets file next to it.
    #[must_use]
    pub fn secrets_path(&self) -> PathBuf {
        folder_of(&self.config).join(SECRETS_FILE)
    }

    /// The folder of backups next to it.
    #[must_use]
    pub fn backups_path(&self) -> PathBuf {
        folder_of(&self.config).join(BACKUPS)
    }

    /// The text of the configuration and its version.
    ///
    /// # Errors
    ///
    /// [`FilesError::Io`] when it cannot be read.
    pub fn read(&self) -> Result<Current, FilesError> {
        let text = std::fs::read_to_string(&self.config).map_err(|source| self.io(source))?;
        let version = version(&text);
        Ok(Current { text, version })
    }

    /// The secrets file.
    ///
    /// # Errors
    ///
    /// As [`SecretsFile::read`].
    pub fn secrets(&self) -> Result<SecretsFile, SecretsError> {
        SecretsFile::read(&self.secrets_path())
    }

    /// Replaces the configuration by `text`, when the file is still at
    /// `version`: first `secrets`, when given, is written; then the file
    /// as it is is kept as the newest backup, and the oldest backups past
    /// [`KEPT_BACKUPS`] are removed; then `text` is written. Each file is
    /// written to a temporary file and renamed. The new version is returned.
    ///
    /// # Errors
    ///
    /// [`FilesError::Changed`] with nothing written when the file is not at
    /// `version`; [`FilesError::Secrets`] or [`FilesError::Io`] when a file
    /// cannot be written.
    pub fn save(
        &self,
        version: &str,
        text: &str,
        secrets: Option<&SecretsFile>,
    ) -> Result<String, FilesError> {
        let current = self.read()?;
        self.same(&current, version)?;
        if let Some(secrets) = secrets {
            secrets.write(&self.secrets_path())?;
        }
        self.keep(&current.text)?;
        self.replace(text)?;
        Ok(self::version(text))
    }

    /// The newest backup, when there is one.
    ///
    /// # Errors
    ///
    /// [`FilesError::Io`] when the folder or the backup cannot be read.
    pub fn newest_backup(&self) -> Result<Option<Backup>, FilesError> {
        let Some(path) = self.backup_paths()?.pop() else {
            return Ok(None);
        };
        let text = std::fs::read_to_string(&path).map_err(|source| FilesError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Ok(Some(Backup { path, text }))
    }

    /// How many backups there are.
    ///
    /// # Errors
    ///
    /// [`FilesError::Io`] when the folder cannot be read.
    pub fn backup_count(&self) -> Result<usize, FilesError> {
        Ok(self.backup_paths()?.len())
    }

    /// Goes back to `backup`, when the file is still at `version`: its text
    /// replaces the configuration and the backup is removed, so that the
    /// next one is the next to go back to. The new version is returned.
    ///
    /// # Errors
    ///
    /// [`FilesError::Changed`] with nothing written when the file is not at
    /// `version`, and [`FilesError::Io`] when a file cannot be written or
    /// removed.
    pub fn restore(&self, version: &str, backup: &Backup) -> Result<String, FilesError> {
        let current = self.read()?;
        self.same(&current, version)?;
        self.replace(&backup.text)?;
        std::fs::remove_file(&backup.path).map_err(|source| FilesError::Io {
            path: backup.path.display().to_string(),
            source,
        })?;
        Ok(self::version(&backup.text))
    }

    /// Refuses a write when `current` is not at `version`.
    fn same(&self, current: &Current, version: &str) -> Result<(), FilesError> {
        if current.version == version {
            Ok(())
        } else {
            Err(FilesError::Changed {
                path: self.config.display().to_string(),
                version: current.version.clone(),
            })
        }
    }

    /// Writes `text` over the configuration, keeping the file's permissions.
    fn replace(&self, text: &str) -> Result<(), FilesError> {
        let folder = folder_of(&self.config);
        let write = || -> std::io::Result<()> {
            let permissions = std::fs::metadata(&self.config)?.permissions();
            let mut file = tempfile::NamedTempFile::new_in(folder)?;
            file.write_all(text.as_bytes())?;
            file.as_file().sync_all()?;
            std::fs::set_permissions(file.path(), permissions)?;
            file.persist(&self.config).map_err(|error| error.error)?;
            Ok(())
        };
        write().map_err(|source| self.io(source))
    }

    /// Keeps `text` as the newest backup, and removes the oldest past
    /// [`KEPT_BACKUPS`].
    fn keep(&self, text: &str) -> Result<(), FilesError> {
        let folder = self.backups_path();
        let io = |source| FilesError::Io {
            path: folder.display().to_string(),
            source,
        };
        std::fs::create_dir_all(&folder).map_err(io)?;
        let paths = self.backup_paths()?;
        let newest = paths
            .last()
            .and_then(|path| number_of(path))
            .map_or(0, |number| number + 1);
        let stamp = jiff::Timestamp::now()
            .as_millisecond()
            .max(0)
            .cast_unsigned();
        let number = newest.max(stamp);
        let path = folder.join(format!("config-{number:020}.toml"));
        write_private(&path, text.as_bytes()).map_err(io)?;
        let mut paths = self.backup_paths()?;
        while paths.len() > KEPT_BACKUPS {
            let oldest = paths.remove(0);
            std::fs::remove_file(&oldest).map_err(io)?;
        }
        Ok(())
    }

    /// The backups, oldest first.
    fn backup_paths(&self) -> Result<Vec<PathBuf>, FilesError> {
        let folder = self.backups_path();
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(FilesError::Io {
                    path: folder.display().to_string(),
                    source,
                });
            }
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| number_of(path).is_some())
            .collect();
        paths.sort();
        Ok(paths)
    }

    fn io(&self, source: std::io::Error) -> FilesError {
        FilesError::Io {
            path: self.config.display().to_string(),
            source,
        }
    }
}

/// The number in the name of a backup, `config-NUMBER.toml`.
fn number_of(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    let digits = name.strip_prefix("config-")?.strip_suffix(".toml")?;
    (digits.len() == 20 && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}
