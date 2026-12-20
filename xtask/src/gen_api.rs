//! `cargo xtask gen-api`: writes the description of the admin API,
//! `web/src/api/openapi.json`, from which the web page's types are
//! generated (`npm run gen:api`). With `--check` it fails when the file is
//! not up to date, without writing.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Where the description is written, from the root of the repository.
const OPENAPI: &str = "web/src/api/openapi.json";

/// Why the description could not be written or checked.
#[derive(Debug, thiserror::Error)]
pub enum GenApiError {
    /// The description could not be turned into JSON.
    #[error("the description of the admin API could not be written as JSON: {0}")]
    Json(String),
    /// The file is missing or differs from the description.
    #[error(
        "{OPENAPI} is not up to date with the admin API; run `cargo xtask gen-api`, then \
         `npm run gen:api` in web/"
    )]
    Stale,
    /// The file could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        source: io::Error,
    },
}

/// The description of the admin API as the file holds it: pretty JSON with
/// a line feed at the end.
fn rendered() -> Result<String, GenApiError> {
    let json = speakmux_server::admin::openapi()
        .to_pretty_json()
        .map_err(|error| GenApiError::Json(error.to_string()))?;
    Ok(format!("{json}\n"))
}

/// Writes the description to `web/src/api/openapi.json` under `repo_root`.
///
/// # Errors
///
/// Returns [`GenApiError::Json`] when it cannot be written as JSON and
/// [`GenApiError::Io`] when the file cannot be written.
pub fn write(repo_root: &Path) -> Result<(), GenApiError> {
    let path = repo_root.join(OPENAPI);
    fs::write(&path, rendered()?).map_err(|source| GenApiError::Io { path, source })
}

/// Checks that `web/src/api/openapi.json` under `repo_root` is the
/// description, byte for byte. Never writes.
///
/// # Errors
///
/// Returns [`GenApiError::Stale`] when it is missing or differs, and
/// [`GenApiError::Io`] when it exists but cannot be read.
pub fn check_fresh(repo_root: &Path) -> Result<(), GenApiError> {
    let path = repo_root.join(OPENAPI);
    let document = rendered()?;
    match fs::read(&path) {
        Ok(existing) if existing == document.as_bytes() => Ok(()),
        Ok(_) => Err(GenApiError::Stale),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(GenApiError::Stale),
        Err(source) => Err(GenApiError::Io { path, source }),
    }
}
