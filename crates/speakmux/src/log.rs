//! The log of a gateway in the background: a file for each day.
//!
//! The files are in `logs/` next to the settings file, here `config.toml`,
//! and are named `config.toml.2026-12-24.log`, with the date in UTC.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use speakmux_core::config::folder_of;
use tracing_appender::rolling::{RollingFileAppender, Rotation};

/// How many files are kept. The oldest goes when a new one begins.
const KEPT: usize = 7;

/// The end of the name of each file.
const END: &str = "log";

/// The folder of the logs of the settings file `config`.
pub fn folder(config: &Path) -> PathBuf {
    folder_of(config).join("logs")
}

/// Logs everything from now on to the files of `config`, a panic too.
///
/// # Errors
///
/// The one problem that the folder or the file could not be made.
pub fn to_files(config: &Path) -> Result<(), String> {
    let folder = folder(config);
    let files = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(name(config).to_string_lossy())
        .filename_suffix(END)
        .max_log_files(KEPT)
        .build(&folder)
        .map_err(|error| format!("{}: no log could be made: {error}", folder.display()))?;
    // A subscriber may already be set, by a test harness for example.
    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(files)
        .try_init();
    std::panic::set_hook(Box::new(|panic| tracing::error!("{panic}")));
    Ok(())
}

/// The log files of `config`, the oldest first.
///
/// # Errors
///
/// What the operating system says when the folder cannot be read. One that
/// does not exist has no files.
pub fn files(config: &Path) -> io::Result<Vec<PathBuf>> {
    let start = format!("{}.", name(config).to_string_lossy());
    let end = format!(".{END}");
    let entries = match std::fs::read_dir(folder(config)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let date = path
            .file_name()
            .and_then(|name| name.to_str()?.strip_prefix(&start)?.strip_suffix(&end));
        if date.is_some_and(is_date) {
            files.push(path);
        }
    }
    // The dates are written so that their order is that of the letters.
    files.sort_unstable();
    Ok(files)
}

/// Whether `text` is written as a date, `2026-12-24`.
fn is_date(text: &str) -> bool {
    text.len() == 10 && text.chars().all(|c| c.is_ascii_digit() || c == '-')
}

fn name(config: &Path) -> OsString {
    config.file_name().unwrap_or_default().to_owned()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_the_logs_of_this_settings_file_are_found_in_order() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config.toml");
        assert!(files(&config).unwrap().is_empty());
        std::fs::create_dir(folder(&config)).unwrap();
        for name in [
            "config.toml.2026-12-24.log",
            "config.toml.2026-12-09.log",
            "other.toml.2026-12-24.log",
            "config.toml.bak.2026-12-24.log",
            "config.toml.2026-12-24.txt",
        ] {
            std::fs::write(folder(&config).join(name), "").unwrap();
        }
        let found: Vec<_> = files(&config)
            .unwrap()
            .iter()
            .map(|path| path.file_name().unwrap().to_owned())
            .collect();
        assert_eq!(
            found,
            ["config.toml.2026-12-09.log", "config.toml.2026-12-24.log"]
        );
    }
}
