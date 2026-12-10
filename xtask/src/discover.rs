//! Finds provider folders under `crates/speakmux-providers/src/`.

use std::fs;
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
/// Files are not provider folders and are skipped. A directory that cannot be
/// listed yields no folders, and so does an entry the operating system fails
/// to report; callers that need to tell a missing directory apart from an
/// empty one check the directory first.
#[must_use]
pub fn discover(providers_src: &Path) -> Vec<ProviderDir> {
    let Ok(entries) = fs::read_dir(providers_src) else {
        return Vec::new();
    };
    let mut dirs: Vec<ProviderDir> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .map(|path| provider_dir(&path))
        .collect();
    dirs.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));
    dirs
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
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => Some(Err(format!("{MANIFEST_FILE} cannot be read: {error}"))),
    }
}
