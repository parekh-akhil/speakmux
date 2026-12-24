//! End-to-end checks of the commands that reach a running gateway:
//! `status`, `stop` and `web` on a `serve` of the same binary, in a home
//! folder of its own.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// A configuration that serves with no provider, on a port the system
/// chooses.
const CONFIG: &str = "[server]\nlisten = \"127.0.0.1:0\"\nshutdown_grace_ms = 500\n";

/// The longest any of these tests waits for something that should happen
/// much sooner.
const BOUND: Duration = Duration::from_secs(20);

/// A home folder with settings in it.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("config.toml"), CONFIG).unwrap();
        Self(folder)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_speakmux"));
        command.args(args).env("SPEAKMUX_HOME", self.0.path());
        command
    }

    /// Runs a command to its end. Its output never holds the key of the run.
    fn run(&self, args: &[&str]) -> Ran {
        let key = self.key();
        let ran = Ran::of(self.command(args).output().unwrap());
        if let Some(key) = key {
            assert!(!ran.stdout.contains(&key), "{args:?}");
            assert!(!ran.stderr.contains(&key), "{args:?}");
        }
        ran
    }

    /// Starts `serve` and waits until it answers.
    fn serve(&self) -> Serving {
        let child = self
            .command(&["serve"])
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let serving = Serving(child);
        self.wait_for("running");
        serving
    }

    fn wait_for(&self, state: &str) {
        let until = Instant::now() + BOUND;
        while self.status()["state"] != state {
            assert!(Instant::now() < until, "not {state} in time");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn status(&self) -> Value {
        let ran = self.run(&["status", "--json"]);
        serde_json::from_str(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
    }

    fn key(&self) -> Option<String> {
        let note = std::fs::read_to_string(self.path("config.toml.run.json")).ok()?;
        let note: Value = serde_json::from_str(&note).ok()?;
        note["reach"]["key"].as_str().map(str::to_owned)
    }
}

/// A `serve` that is ended with the test, whatever happens in it.
struct Serving(Child);

impl Serving {
    fn code(&mut self) -> Option<i32> {
        let until = Instant::now() + BOUND;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status.code();
            }
            assert!(Instant::now() < until, "the gateway still runs");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Debug)]
struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Ran {
    fn of(output: Output) -> Self {
        Self {
            code: output.status.code(),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }
}

#[test]
fn a_gateway_is_found_stopped_and_gone() {
    let home = Home::new();
    let before = home.run(&["status"]);
    assert_eq!(before.code, Some(3));
    assert!(before.stdout.contains("is not running"), "{before:?}");
    assert!(!before.stdout.contains("unexpectedly"), "{before:?}");

    let mut serving = home.serve();
    let status = home.status();
    assert_eq!(status["pid"], serving.0.id());
    assert_eq!(status["providers"], serde_json::json!([]));
    assert_eq!(status["notices"], serde_json::json!([]));
    let shown = home.run(&["status"]);
    assert_eq!(shown.code, Some(0));
    let url = status["url"].as_str().unwrap();
    assert!(shown.stdout.contains(url), "{shown:?}");

    let stopped = home.run(&["stop"]);
    assert_eq!(stopped.code, Some(0), "{stopped:?}");
    assert!(stopped.stdout.contains("has stopped"), "{stopped:?}");
    assert_eq!(serving.code(), Some(0));
    assert_eq!(home.status()["state"], "stopped");
    assert_eq!(home.status()["ended_unexpectedly"], false);
    assert!(!home.path("config.toml.run.json").exists());

    let again = home.run(&["stop"]);
    assert_eq!(again.code, Some(0));
    assert!(again.stdout.contains("is not running"), "{again:?}");
}

#[test]
fn a_second_gateway_with_the_same_file_is_refused() {
    let home = Home::new();
    let _serving = home.serve();

    let second = home.run(&["serve"]);

    assert_eq!(second.code, Some(1));
    assert!(second.stderr.contains("already runs"), "{second:?}");
    assert_eq!(home.status()["state"], "running", "the first goes on");
}

#[test]
fn a_gateway_that_was_cut_off_is_told_from_one_that_was_stopped() {
    let home = Home::new();
    let mut serving = home.serve();
    serving.0.kill().unwrap();
    serving.0.wait().unwrap();

    let after = home.run(&["status"]);
    assert_eq!(after.code, Some(3));
    assert!(after.stdout.contains("ended unexpectedly"), "{after:?}");

    let _next = home.serve();
    assert_eq!(home.status()["state"], "running");
}

#[test]
fn a_forced_stop_ends_the_gateway_at_once() {
    let home = Home::new();
    let mut serving = home.serve();

    let forced = home.run(&["stop", "--force"]);

    assert_eq!(forced.code, Some(0), "{forced:?}");
    assert_ne!(serving.code(), Some(0));
    assert_eq!(home.status()["ended_unexpectedly"], false);
}

/// A gateway whose settings were broken by hand meanwhile can still be
/// found and stopped, and `status` names the problem.
#[test]
fn a_mistake_in_the_file_does_not_hide_the_gateway() {
    let home = Home::new();
    let mut serving = home.serve();
    std::fs::write(home.path("config.toml"), "[server]\nlisten = 7\n").unwrap();

    let status = home.run(&["status"]);
    assert_eq!(status.code, Some(0), "{status:?}");
    assert!(status.stdout.contains("changed by hand"), "{status:?}");
    assert!(status.stdout.contains("line 2:"), "{status:?}");

    assert_eq!(home.run(&["stop"]).code, Some(0));
    assert_eq!(serving.code(), Some(0));
}

#[test]
fn web_gives_a_setup_link_and_then_the_address() {
    let home = Home::new();
    let nothing = home.run(&["web", "--print"]);
    assert_eq!(nothing.code, Some(1));
    assert!(nothing.stderr.contains("is not running"), "{nothing:?}");

    let _serving = home.serve();
    let url = home.status()["url"].as_str().unwrap().to_owned();
    let link = home.run(&["web"]);
    assert_eq!(link.code, Some(0));
    assert!(
        link.stdout.contains(&format!("{url}/setup#code=")),
        "{link:?}"
    );

    set_password(&home);
    let page = home.run(&["web", "--print"]);
    assert_eq!(page.stdout.trim(), format!("{url}/"));
}

fn set_password(home: &Home) {
    use std::io::Write as _;
    let mut child = home
        .command(&["admin", "reset-password"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"correct horse battery staple\n").unwrap();
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

/// Two settings files of one folder are two gateways.
#[test]
fn a_gateway_is_found_by_its_own_file() {
    let home = Home::new();
    let _serving = home.serve();
    let other = home.path("other.toml");
    std::fs::write(&other, CONFIG).unwrap();

    let status = home.run(&["status", "--config", shown(&other)]);

    assert_eq!(status.code, Some(3), "{status:?}");
}

fn shown(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// `docker stop`, systemd and launchd send SIGTERM.
#[cfg(unix)]
#[test]
fn sigterm_stops_the_gateway_in_order() {
    let home = Home::new();
    let mut serving = home.serve();

    let sent = Command::new("kill")
        .args(["-TERM", &serving.0.id().to_string()])
        .status()
        .unwrap();

    assert!(sent.success());
    assert_eq!(serving.code(), Some(0));
    assert_eq!(home.status()["ended_unexpectedly"], false);
}

#[test]
fn a_misspelt_command_gets_the_nearest_one_and_the_help() {
    let home = Home::new();

    let ran = home.run(&["statsu"]);

    assert_eq!(ran.code, Some(2));
    assert_eq!(ran.stdout, "");
    for part in ["'statsu'", "'status'", "Commands:", "Examples:"] {
        assert!(ran.stderr.contains(part), "`{part}` in {}", ran.stderr);
    }
}
