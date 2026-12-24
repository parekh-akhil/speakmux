//! Where the settings are: the file every command reads.
//!
//! `--config` names a file. Without it the file is `config.toml` in the
//! home folder of speakmux: the folder that `SPEAKMUX_HOME` names, or
//! `.speakmux` in the user's own folder. It is never the current folder,
//! because a command is typed from any project, and many projects have a
//! `config.toml` of their own.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The variable that names another home folder.
pub const HOME_VARIABLE: &str = "SPEAKMUX_HOME";

/// The home folder, inside the user's own folder.
const FOLDER: &str = ".speakmux";

/// The name of the settings file.
const FILE: &str = "config.toml";

/// The settings file of a command: `given` with `--config`, or the one in
/// the home folder. The one problem is a user without a folder.
pub fn settings(given: Option<PathBuf>) -> Result<PathBuf, String> {
    match given {
        Some(path) => Ok(path),
        None => of_home().ok_or_else(|| {
            format!(
                "your home folder is not known, so there is no settings file to read: name one \
                 with `--config <PATH>`, or set {HOME_VARIABLE} to a folder"
            )
        }),
    }
}

/// What to do about a settings file at `path` that does not exist.
pub fn missing(path: &Path) -> &'static str {
    let asked_for = of_home().is_none_or(|home| home != path);
    if asked_for {
        "`--config <PATH>` names the file to read"
    } else if Path::new(FILE).is_file() {
        "this folder has a `config.toml`: add `--config config.toml` to use it"
    } else {
        "save your settings there, or name another file with `--config <PATH>`"
    }
}

/// The settings file in the home folder.
fn of_home() -> Option<PathBuf> {
    folder(std::env::var_os(HOME_VARIABLE), std::env::home_dir()).map(|folder| folder.join(FILE))
}

/// The settings file in the user's own folder, whatever [`HOME_VARIABLE`]
/// says.
pub fn usual() -> Option<PathBuf> {
    folder(None, std::env::home_dir()).map(|folder| folder.join(FILE))
}

/// The home folder, from the value of [`HOME_VARIABLE`] and the user's own
/// folder. A variable set to nothing counts as not set.
fn folder(variable: Option<OsString>, user: Option<PathBuf>) -> Option<PathBuf> {
    let some = |path: &PathBuf| !path.as_os_str().is_empty();
    variable
        .map(PathBuf::from)
        .filter(some)
        .or_else(|| user.filter(some).map(|user| user.join(FOLDER)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_wins_over_the_users_folder() {
        let user = || Some(PathBuf::from("/home/zq"));
        assert_eq!(
            folder(Some("/data/smx".into()), user()),
            Some(PathBuf::from("/data/smx"))
        );
        assert_eq!(
            folder(None, user()),
            Some(Path::new("/home/zq").join(FOLDER))
        );
        assert_eq!(
            folder(Some("".into()), user()),
            Some(Path::new("/home/zq").join(FOLDER))
        );
        assert_eq!(folder(None, None), None);
        assert_eq!(folder(None, Some(PathBuf::new())), None);
    }
}
