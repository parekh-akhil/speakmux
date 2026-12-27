//! Where the settings are: the file every command reads.
//!
//! `--config` names a file. Without it the file is `config.toml` in the
//! home folder of speakmux: the folder that `SPEAKMUX_HOME` names, or
//! `.speakmux` in the user's own folder. It is never the current folder,
//! because a command is typed from any project, and many projects have a
//! `config.toml` of their own.

use std::ffi::OsString;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};

use speakmux_core::config::folder_of;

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

/// The port of a new gateway.
pub const PORT: u16 = 8080;

/// How many ports after the usual one are tried for a free one.
const PORTS: u16 = 20;

/// What a new settings file holds, before the port and a line end.
const NEW: &str = "\
# The settings of speakmux. The web page and commands such as `speakmux provider
# add` change this file, and so may you: `speakmux restart` uses what you changed.
# Every setting: https://github.com/parekh-akhil/speakmux/blob/main/docs/configuration.md

[server]
listen = \"127.0.0.1:";

/// Makes the settings file at `path`, and its folder, when there is none.
/// The folder is for its owner only on Unix. Its gateway will listen on
/// [`PORT`], or on the next port that is free. The port, when it was made.
///
/// # Errors
///
/// The one problem that it could not be made.
pub fn make(path: &Path) -> Result<Option<u16>, String> {
    if path.exists() {
        return Ok(None);
    }
    let port = free_port(PORT);
    let make = || {
        let folder = folder_of(path);
        if !folder.is_dir() {
            let mut builder = std::fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder.create(folder)?;
        }
        std::fs::write(path, format!("{NEW}{port}\"\n"))
    };
    make().map_err(|error| format!("{}: could not be made: {error}", path.display()))?;
    Ok(Some(port))
}

/// The first port from `usual` on that no program uses; `usual` when there is
/// none near it, so that the start says what is wrong.
fn free_port(usual: u16) -> u16 {
    (usual..usual.saturating_add(PORTS))
        .find(|port| TcpListener::bind((Ipv4Addr::LOCALHOST, *port)).is_ok())
        .unwrap_or(usual)
}

/// What to do about a settings file at `path` that does not exist.
pub fn missing(path: &Path) -> &'static str {
    let asked_for = of_home().is_none_or(|home| home != path);
    if asked_for {
        "`--config <PATH>` names the file to read"
    } else if Path::new(FILE).is_file() {
        "this folder has a `config.toml`: add `--config config.toml` to use it"
    } else {
        "`speakmux setup` makes it, and `--config <PATH>` names another file"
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
    fn a_port_that_is_taken_is_passed_over() {
        let Ok(taken) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else {
            return;
        };
        let port = taken.local_addr().map_or(0, |address| address.port());
        assert_ne!(free_port(port), port);
    }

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
