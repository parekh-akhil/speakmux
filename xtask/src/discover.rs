//! Finds provider folders under `crates/speakmux-providers/src/`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// File name of a provider's manifest inside its folder.
pub const MANIFEST_FILE: &str = "provider.toml";

/// One provider folder: a directory directly under the providers source directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderDir {
    /// Folder name.
    pub dir_name: String,
    /// Path to the folder.
    pub path: PathBuf,
    /// `None` when the folder has no `provider.toml`; otherwise its text, or a
    /// description of why it could not be read as UTF-8 text.
    pub manifest_text: Option<Result<String, String>>,
}

/// Lists the provider folders directly under `providers_src`, sorted by folder name.
///
/// Files are not provider folders and are skipped.
///
/// # Errors
///
/// Returns the operating system's error when `providers_src` does not exist,
/// is not a directory or cannot be listed, or when any entry in it cannot be
/// read or inspected (for example a link to a missing folder), so that an I/O
/// failure is never mistaken for an empty directory or a skipped folder. An
/// entry that cannot be inspected is named in the error message.
pub fn discover(providers_src: &Path) -> io::Result<Vec<ProviderDir>> {
    let mut dirs = Vec::new();
    for entry in fs::read_dir(providers_src)? {
        let path = entry?.path();
        let metadata = fs::metadata(&path).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("{} cannot be inspected: {error}", path.display()),
            )
        })?;
        if metadata.is_dir() {
            dirs.push(provider_dir(&path));
        }
    }
    dirs.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));
    Ok(dirs)
}

fn provider_dir(path: &Path) -> ProviderDir {
    let dir_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    ProviderDir {
        dir_name,
        path: path.to_path_buf(),
        manifest_text: read_manifest(&path.join(MANIFEST_FILE)),
    }
}

fn read_manifest(path: &Path) -> Option<Result<String, String>> {
    match fs::read(path) {
        Ok(bytes) => Some(
            String::from_utf8(bytes).map_err(|_| format!("{MANIFEST_FILE} is not valid UTF-8")),
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => Some(Err(format!("{MANIFEST_FILE} cannot be read: {error}"))),
    }
}
