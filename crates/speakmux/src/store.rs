//! Where the store of a configuration file is, and opening it.

use std::path::{Path, PathBuf};

use speakmux_core::config::Config;
use speakmux_store::Store;

/// The path of the store of `config`, read from the file at `path`: its
/// `[store] path`, which, when relative, starts at the folder of that file.
pub(crate) fn path_of(config: &Config, path: &Path) -> PathBuf {
    let folder = path.parent().unwrap_or_else(|| Path::new(""));
    folder.join(&config.store.path)
}

/// Opens the store of `config`, read from the file at `path` shown as
/// `shown`, or gives the one problem that it could not be opened.
pub(crate) fn open(config: &Config, path: &Path, shown: &str) -> Result<Store, String> {
    Store::open(&path_of(config, path)).map_err(|error| format!("{shown}: {error}"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use speakmux_core::config::load;

    use super::*;

    #[test]
    fn a_relative_store_starts_at_the_folder_of_the_file() {
        let config = load("", "c.toml").unwrap();
        assert_eq!(
            path_of(&config, Path::new("deploy/config.toml")),
            Path::new("deploy/speakmux.db")
        );
        assert_eq!(
            path_of(&config, Path::new("config.toml")),
            Path::new("speakmux.db")
        );
        let absolute = load("[store]\npath = \"/var/lib/s.db\"\n", "c.toml").unwrap();
        assert_eq!(
            path_of(&absolute, Path::new("deploy/config.toml")),
            Path::new("/var/lib/s.db")
        );
    }
}
