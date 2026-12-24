//! Whether a gateway runs with a settings file, and how to reach it.
//!
//! Two files stand next to the settings file, here `config.toml`:
//!
//! - `config.toml.lock`, which the gateway holds locked for as long as it
//!   runs. The operating system lets go of the lock when the process ends,
//!   however it ends, so the lock alone says whether a gateway runs. A
//!   process number never does: an old one may belong to another program by
//!   now. The file itself stays.
//! - `config.toml.run.json`, which says how to reach the gateway and holds
//!   the key of this run ([`speakmux_server::admin::Admin::take_commands`]).
//!   Only its owner may read it on Unix; on Windows it has the access of its
//!   folder, as the secrets file has. An orderly stop removes it, so one that
//!   is left without a lock tells of a gateway that ended unexpectedly.
//!
//! They are two files because Windows may keep others from reading a locked
//! one. A third, `config.toml.failed.txt`, says why a gateway in the background
//! did not start; the next one that does removes it.

use std::ffi::OsString;
use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use speakmux_core::config::write_private;

/// How often and how many times a gateway that starts tries for the lock: a
/// command that looks at the lock holds it for a moment.
const TRY_EVERY: Duration = Duration::from_millis(50);
const TRIES: u32 = 20;

/// How long a look waits for a note that fits the lock, as long as
/// [`Held::take`] tries for it.
const SETTLES: Duration = TRY_EVERY.saturating_mul(TRIES);

/// How long the address of a note may take to accept a connection. It is on
/// this computer.
const CONNECTS: Duration = Duration::from_millis(250);

/// What a running gateway says of itself. Its `Debug` output has no key.
#[derive(Clone, Serialize, Deserialize)]
pub struct RunNote {
    /// Its process.
    pub pid: u32,
    /// Its version of speakmux.
    pub version: String,
    /// When it started, in seconds since 1970.
    pub started_at: u64,
    /// Whether it runs in the background and not in a terminal.
    #[serde(default)]
    pub background: bool,
    /// How to reach it, once it answers.
    pub reach: Option<Reach>,
}

/// How a command reaches a running gateway.
#[derive(Clone, Serialize, Deserialize)]
pub struct Reach {
    /// The address to connect to.
    pub address: SocketAddr,
    /// The key of this run.
    pub key: String,
}

impl fmt::Debug for RunNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunNote")
            .field("pid", &self.pid)
            .field("version", &self.version)
            .field("started_at", &self.started_at)
            .field("background", &self.background)
            .field("address", &self.reach.as_ref().map(|reach| reach.address))
            .finish()
    }
}

/// What a look at the lock and the note found.
#[derive(Debug)]
pub enum Seen {
    /// No gateway runs. The note is of one that ended unexpectedly.
    Stopped(Option<RunNote>),
    /// A gateway runs. It has no note when this user may not read it.
    Running(Option<RunNote>),
}

/// Looks whether a gateway runs with the settings file `config`.
///
/// # Errors
///
/// What the operating system says when the lock cannot be opened or asked.
pub fn look(config: &Path) -> io::Result<Seen> {
    // One that has just taken the lock removes the note that a crash left and
    // writes its own a moment later, and one that ends removes its note a
    // moment before it lets go. So a lock without a note, or with one whose
    // address nobody answers at, is looked at again for a while.
    let until = Instant::now() + SETTLES;
    loop {
        if !is_held(config)? {
            return Ok(Seen::Stopped(note(config)));
        }
        let note = note(config);
        if note.as_ref().is_some_and(fits) || Instant::now() >= until {
            return Ok(Seen::Running(note));
        }
        std::thread::sleep(TRY_EVERY);
    }
}

/// Whether a gateway holds the lock of the settings file `config`.
///
/// # Errors
///
/// What the operating system says when the lock cannot be opened or asked.
pub fn is_held(config: &Path) -> io::Result<bool> {
    let lock = match OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock_path(config))
    {
        Ok(lock) => lock,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    // The lock goes when `lock` is closed, at the end of this function.
    match lock.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Whether `note` can be that of the gateway which holds the lock: it is
/// starting, or something answers where it says.
fn fits(note: &RunNote) -> bool {
    note.reach
        .as_ref()
        .is_none_or(|reach| TcpStream::connect_timeout(&reach.address, CONNECTS).is_ok())
}

/// Why a gateway could not take the lock.
#[derive(Debug)]
pub enum NotHeld {
    /// Another gateway runs with the same settings file.
    Taken(Option<RunNote>),
    /// The lock could not be made or asked for.
    Io(io::Error),
}

/// The lock of a gateway that runs, and its note. Dropping it removes the
/// note and lets go of the lock.
#[derive(Debug)]
pub struct Held {
    // Closed last, after the note is gone.
    note: NotePath,
    background: bool,
    _lock: File,
}

/// The path of a note, removed with [`NotePath::remove`].
#[derive(Debug, Clone)]
pub struct NotePath(PathBuf);

impl NotePath {
    /// Removes the note: the gateway ends as it was asked to.
    pub fn remove(&self) {
        // One that is gone already needs no removing, and one that cannot be
        // removed only makes the next look call this end unexpected.
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Held {
    /// Takes the lock of the settings file `config` for this process, and
    /// writes a note that it is starting, in the `background` or not. What
    /// kept an earlier one from starting is forgotten.
    ///
    /// # Errors
    ///
    /// [`NotHeld::Taken`] when another gateway holds it, and
    /// [`NotHeld::Io`] when the files cannot be written.
    pub fn take(config: &Path, background: bool) -> Result<Self, NotHeld> {
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path(config))
            .map_err(NotHeld::Io)?;
        let mut tries = 0;
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if tries < TRIES => {
                    tries += 1;
                    std::thread::sleep(TRY_EVERY);
                }
                Err(TryLockError::WouldBlock) => return Err(NotHeld::Taken(note(config))),
                Err(TryLockError::Error(error)) => return Err(NotHeld::Io(error)),
            }
        }
        let held = Self {
            note: NotePath(note_path(config)),
            background,
            _lock: lock,
        };
        // Whatever an earlier run left no longer counts, its process number
        // above all: it may be another program's by now.
        held.note.remove();
        forget_failure(config);
        held.write(None).map_err(NotHeld::Io)?;
        Ok(held)
    }

    /// Writes down how to reach this gateway, which listens on `address`,
    /// with `key`.
    ///
    /// # Errors
    ///
    /// What the operating system says when the note cannot be written.
    pub fn answers(&self, address: SocketAddr, key: String) -> io::Result<()> {
        self.write(Some(Reach {
            address: reachable(address),
            key,
        }))
    }

    /// Where the note is, for a process that ends without dropping this.
    pub fn note(&self) -> NotePath {
        self.note.clone()
    }

    fn write(&self, reach: Option<Reach>) -> io::Result<()> {
        let note = RunNote {
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            started_at: now(),
            background: self.background,
            reach,
        };
        let text = serde_json::to_string_pretty(&note)?;
        write_private(&self.note.0, text.as_bytes())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.note.remove();
    }
}

/// Removes the note of a gateway that was ended from outside.
pub fn forget(config: &Path) {
    NotePath(note_path(config)).remove();
}

/// Writes down why a gateway in the background did not start, for the command
/// that started it: nobody sees what it prints.
pub fn write_failure(config: &Path, problems: &str) {
    // The log has it too, so nothing is lost when this cannot be written.
    let _ = write_private(&failure_path(config), problems.as_bytes());
}

/// Why the last gateway in the background did not start.
pub fn failure(config: &Path) -> Option<String> {
    std::fs::read_to_string(failure_path(config)).ok()
}

/// Removes what [`write_failure`] wrote.
pub fn forget_failure(config: &Path) {
    // One that is gone already needs no removing.
    let _ = std::fs::remove_file(failure_path(config));
}

/// The seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The note next to `config`, when there is one that can be read.
fn note(config: &Path) -> Option<RunNote> {
    let text = std::fs::read_to_string(note_path(config)).ok()?;
    serde_json::from_str(&text).ok()
}

fn lock_path(config: &Path) -> PathBuf {
    beside(config, ".lock")
}

fn note_path(config: &Path) -> PathBuf {
    beside(config, ".run.json")
}

fn failure_path(config: &Path) -> PathBuf {
    beside(config, ".failed.txt")
}

/// The path of `config` with `end` after its name. The name of the settings
/// file is part of it because one folder may hold several.
fn beside(config: &Path, end: &str) -> PathBuf {
    let mut path = OsString::from(config);
    path.push(end);
    path.into()
}

/// The address a program on this computer connects to for a gateway that
/// listens on `address`: the loopback address when it listens on every one.
pub fn reachable(address: SocketAddr) -> SocketAddr {
    let ip = match address.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
        IpAddr::V6(ip) if ip.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
        ip => ip,
    };
    SocketAddr::new(ip, address.port())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    fn folder() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("config.toml");
        (folder, config)
    }

    #[test]
    fn a_gateway_is_seen_for_as_long_as_it_holds_the_lock() {
        let (_folder, config) = folder();
        assert!(matches!(look(&config).unwrap(), Seen::Stopped(None)));

        let held = Held::take(&config, false).unwrap();
        let Seen::Running(Some(starting)) = look(&config).unwrap() else {
            panic!("a gateway that starts");
        };
        assert_eq!(starting.pid, std::process::id());
        assert!(starting.reach.is_none());

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        held.answers(
            ([0, 0, 0, 0], address.port()).into(),
            "smxrun_zq".to_owned(),
        )
        .unwrap();
        let Seen::Running(Some(note)) = look(&config).unwrap() else {
            panic!("a gateway that answers");
        };
        assert!(!format!("{note:?}").contains("smxrun_zq"));
        let reach = note.reach.unwrap();
        assert_eq!(reach.address, address);
        assert_eq!(reach.key, "smxrun_zq");

        drop(held);
        assert!(matches!(look(&config).unwrap(), Seen::Stopped(None)));
    }

    #[test]
    fn a_note_without_a_lock_tells_of_an_unexpected_end() {
        let (_folder, config) = folder();
        let held = Held::take(&config, false).unwrap();
        let text = std::fs::read(note_path(&config)).unwrap();
        drop(held);
        std::fs::write(note_path(&config), text).unwrap();

        assert!(matches!(look(&config).unwrap(), Seen::Stopped(Some(_))));

        let _next = Held::take(&config, false).unwrap();
        assert!(matches!(
            look(&config).unwrap(),
            Seen::Running(Some(RunNote { reach: None, .. }))
        ));
    }

    /// The lock is taken a moment before the note that a crash left is gone.
    #[test]
    fn a_note_that_a_crash_left_is_not_taken_for_the_next_gateway() {
        let (_folder, config) = folder();
        let held = Held::take(&config, false).unwrap();
        let gone = TcpListener::bind("127.0.0.1:0").unwrap();
        held.answers(gone.local_addr().unwrap(), "smxrun_old".to_owned())
            .unwrap();
        drop(gone);

        let next = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = next.local_addr().unwrap();
        let seen = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(TRY_EVERY * 3);
                held.answers(address, "smxrun_next".to_owned()).unwrap();
            });
            look(&config).unwrap()
        });
        let Seen::Running(Some(note)) = seen else {
            panic!("{seen:?}");
        };
        assert_eq!(note.reach.unwrap().address, address);
    }

    #[test]
    fn a_second_gateway_does_not_get_the_lock() {
        let (_folder, config) = folder();
        let _held = Held::take(&config, false).unwrap();
        assert!(matches!(
            Held::take(&config, false),
            Err(NotHeld::Taken(Some(_)))
        ));
        // Another settings file of the same folder is another gateway's.
        assert!(Held::take(&config.with_file_name("other.toml"), true).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn only_its_owner_may_read_the_note() {
        use std::os::unix::fs::PermissionsExt as _;
        let (_folder, config) = folder();
        let held = Held::take(&config, false).unwrap();
        held.answers(([127, 0, 0, 1], 1).into(), "smxrun_zq".to_owned())
            .unwrap();
        let mode = std::fs::metadata(note_path(&config)).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o600);
    }
}
