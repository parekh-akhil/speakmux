//! Running the gateway in the background, with what each system offers for
//! it: a systemd user service on Linux, a launchd agent on macOS, and a
//! plain hidden process on Windows and wherever the first two are missing.
//!
//! Whatever starts it, the gateway is `speakmux serve --background` with its
//! settings file, and it is stopped by its admin API, which ends it with exit
//! code 0. systemd and launchd start it again only after a crash.

mod launchd;
mod plain;
mod systemd;
mod windows;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use speakmux_core::config::{folder_of, version};

use crate::home;

/// The variable that, set to `none`, keeps systemd and launchd out of it.
const SERVICE_VARIABLE: &str = "SPEAKMUX_SERVICE";

/// A gateway to run in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// Its name with the system: `speakmux` for the settings in the user's
    /// own `.speakmux`, and one of its own for every other settings file.
    pub name: String,
    /// The program.
    pub program: PathBuf,
    /// The settings file, from the root.
    pub config: PathBuf,
}

/// What runs and restarts the gateway.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    /// `systemctl --user`.
    Systemd,
    /// `launchctl`.
    Launchd,
    /// Nothing: a process of its own, started again by nobody.
    Plain,
}

/// Whether the gateway starts when its user signs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtSignIn {
    /// It does.
    On,
    /// It does not.
    Off,
    /// This system offers no way that speakmux knows.
    NotOffered,
}

impl Service {
    /// The gateway of this program with the settings file `config`.
    ///
    /// # Errors
    ///
    /// The one problem: the program or the file has no path from the root,
    /// or one that no service file can hold.
    pub fn of(config: &Path) -> Result<Self, String> {
        let program = std::env::current_exe()
            .map_err(|error| format!("the path of this program is not known: {error}"))?;
        let config = std::path::absolute(config)
            .map_err(|error| format!("{}: {error}", config.display()))?;
        for path in [&program, &config] {
            let fits = path
                .to_str()
                .is_some_and(|text| !text.chars().any(char::is_control));
            if !fits {
                return Err(format!(
                    "{}: this path holds characters that cannot be written into a service",
                    path.display()
                ));
            }
        }
        Ok(Self {
            name: name_of(&config, home::usual().as_deref()),
            program,
            config,
        })
    }

    /// The words after the program that run the gateway in the background.
    fn arguments(&self) -> [String; 4] {
        [
            "serve".to_owned(),
            "--background".to_owned(),
            "--config".to_owned(),
            self.config.display().to_string(),
        ]
    }

    /// The folder of the settings file, where the gateway runs, so that it
    /// keeps no other folder in use.
    fn folder(&self) -> &Path {
        folder_of(&self.config)
    }
}

/// The name of the gateway of `config`, `usual` being the settings file in
/// the user's own folder.
fn name_of(config: &Path, usual: Option<&Path>) -> String {
    if usual == Some(config) {
        return "speakmux".to_owned();
    }
    let hash = version(&config.display().to_string());
    format!("speakmux-{}", &hash[..8])
}

impl Manager {
    /// What this system has, or [`Plain`](Self::Plain) while
    /// [`SERVICE_VARIABLE`] is `none`.
    pub fn found() -> Self {
        if std::env::var_os(SERVICE_VARIABLE).is_some_and(|value| value == "none") {
            Self::Plain
        } else if cfg!(target_os = "macos") {
            Self::Launchd
        } else if cfg!(target_os = "linux") && systemd::answers() {
            Self::Systemd
        } else {
            Self::Plain
        }
    }

    /// Starts `service`. A `grace` of milliseconds is what the gateway
    /// gives requests in progress when the system stops it.
    ///
    /// # Errors
    ///
    /// The one problem that kept it from being started.
    pub fn start(self, service: &Service, grace: u64) -> Result<(), String> {
        match self {
            Self::Systemd => systemd::start(service, grace),
            Self::Launchd => launchd::start(service, grace),
            Self::Plain if cfg!(windows) => windows::start(service),
            Self::Plain => plain::start(service),
        }
    }

    /// Tells the system that the gateway was ended from outside and is not
    /// to be started again.
    pub fn settle(self, service: &Service) {
        match self {
            Self::Systemd => systemd::settle(service),
            Self::Launchd => launchd::settle(service),
            Self::Plain => {}
        }
    }

    /// What to tell a user whose gateway ends when they sign out, where that
    /// may surprise them: on a Linux server that they left.
    pub fn ends_with_the_session(self) -> Option<&'static str> {
        (self == Self::Systemd && !systemd::lingers()).then_some(
            "It ends when you sign out of this computer. `loginctl enable-linger` keeps it \
             running, and with `speakmux autostart on` starts it with the computer.",
        )
    }

    /// Whether `service` starts at sign-in.
    pub fn at_sign_in(self, service: &Service) -> AtSignIn {
        match self {
            Self::Systemd => systemd::at_sign_in(service),
            Self::Launchd => launchd::at_sign_in(service),
            Self::Plain if cfg!(windows) => windows::at_sign_in(service),
            Self::Plain => AtSignIn::NotOffered,
        }
    }

    /// Makes `service` start at sign-in from now on, or no longer.
    ///
    /// # Errors
    ///
    /// The one problem that kept it from being changed.
    pub fn set_at_sign_in(self, service: &Service, on: bool, grace: u64) -> Result<(), String> {
        match self {
            Self::Systemd => systemd::set_at_sign_in(service, on, grace),
            Self::Launchd => launchd::set_at_sign_in(service, on, grace),
            Self::Plain if cfg!(windows) => windows::set_at_sign_in(service, on),
            Self::Plain if !on => Ok(()),
            Self::Plain => Err(
                "starting at sign-in needs a systemd user session, which this system or this \
                 login does not have. Have your own startup files run `speakmux start` instead."
                    .to_owned(),
            ),
        }
    }

    /// Removes the file that [`start`](Self::start) left outside the folder
    /// of the settings, and says whether none is left. Only systemd has one:
    /// that of launchd is there only while starting at sign-in is on.
    ///
    /// The file of a gateway that runs is kept. One that is just ending is
    /// given `patience`.
    ///
    /// # Errors
    ///
    /// The one problem that kept it from being removed.
    pub fn clear(self, service: &Service, patience: Duration) -> Result<bool, String> {
        match self {
            Self::Systemd => systemd::clear(service, patience),
            Self::Launchd | Self::Plain => Ok(true),
        }
    }
}

/// Runs `program` with `args` to its end, seen by nobody.
///
/// # Errors
///
/// The one problem: it could not be run, or it failed; what it printed on
/// standard error is part of it.
fn run(program: &str, args: &[&str]) -> Result<Output, String> {
    let shown = format!("{program} {}", args.join(" "));
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("`{shown}` could not be run: {error}"))?;
    if output.status.success() {
        return Ok(output);
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(format!("`{shown}` failed: {}", said.trim()))
}

/// Writes `text` to `path`, and makes its folder.
fn write(path: &Path, text: &str) -> Result<(), String> {
    let write = || {
        std::fs::create_dir_all(folder_of(path))?;
        std::fs::write(path, text)
    };
    write().map_err(|error| format!("{}: {error}", path.display()))
}

/// Removes `path`; one that is not there is not a problem.
fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {error}", path.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
pub(super) fn example() -> Service {
    Service {
        name: "speakmux".to_owned(),
        program: PathBuf::from("/opt/zq bin/speakmux"),
        config: PathBuf::from("/home/zq/a & b/100%/config.toml"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_usual_settings_have_the_plain_name() {
        let usual = Path::new("/home/zq/.speakmux/config.toml");
        assert_eq!(name_of(usual, Some(usual)), "speakmux");
        let other = name_of(Path::new("/srv/config.toml"), Some(usual));
        assert!(other.starts_with("speakmux-"), "{other}");
        assert_eq!(other.len(), "speakmux-".len() + 8);
        assert_eq!(other, name_of(Path::new("/srv/config.toml"), None));
        assert_ne!(other, name_of(Path::new("/srv/b.toml"), None));
    }
}
