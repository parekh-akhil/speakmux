//! A home folder of speakmux for a test, and its commands run in it.
#![allow(dead_code, clippy::unwrap_used, clippy::panic)]

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// A configuration that serves with no provider, on a port the system
/// chooses.
pub const CONFIG: &str = "[server]\nlisten = \"127.0.0.1:0\"\nshutdown_grace_ms = 500\n";

/// The longest any of these tests waits for something that should happen
/// much sooner.
pub const BOUND: Duration = Duration::from_secs(20);

/// A home folder with settings in it.
pub struct Home(tempfile::TempDir);

impl Home {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("config.toml"), CONFIG).unwrap();
        Self(folder)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_speakmux"));
        command
            .args(args)
            .env("SPEAKMUX_HOME", self.0.path())
            // A test leaves the user's own services alone.
            .env("SPEAKMUX_SERVICE", "none");
        command
    }

    /// Runs a command to its end. Its output never holds the key of the run.
    pub fn run(&self, args: &[&str]) -> Ran {
        let key = self.key();
        let ran = Ran::of(self.command(args).output().unwrap());
        if let Some(key) = key {
            assert!(!ran.stdout.contains(&key), "{args:?}");
            assert!(!ran.stderr.contains(&key), "{args:?}");
        }
        ran
    }

    /// Starts `serve` and waits until it answers.
    pub fn serve(&self) -> Serving {
        let child = self
            .command(&["serve"])
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let serving = Serving(child);
        self.wait_for("running");
        serving
    }

    pub fn wait_for(&self, state: &str) {
        let until = Instant::now() + BOUND;
        while self.status()["state"] != state {
            assert!(Instant::now() < until, "not {state} in time");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn status(&self) -> Value {
        let ran = self.run(&["status", "--json"]);
        serde_json::from_str(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
    }

    pub fn key(&self) -> Option<String> {
        let note = std::fs::read_to_string(self.path("config.toml.run.json")).ok()?;
        let note: Value = serde_json::from_str(&note).ok()?;
        note["reach"]["key"].as_str().map(str::to_owned)
    }
}

/// A `serve` that is ended with the test, whatever happens in it.
pub struct Serving(pub Child);

impl Serving {
    pub fn code(&mut self) -> Option<i32> {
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
pub struct Ran {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Ran {
    pub fn of(output: Output) -> Self {
        Self {
            code: output.status.code(),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }
}

/// A key that [`Provider`] knows.
pub const GOOD: &str = "zq-good-key-1234";
/// Another one.
pub const OTHER: &str = "zq-other-key-5678";

/// A server that lists one model to whoever sends a key it knows.
pub struct Provider(String);

impl Provider {
    pub fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let lines: Vec<String> = BufReader::new(&stream)
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let known = lines
                    .iter()
                    .any(|line| line.ends_with(GOOD) || line.ends_with(OTHER));
                let (status, body) = if known {
                    ("200 OK", r#"{"object":"list","data":[{"id":"zq-stt"}]}"#)
                } else {
                    ("401 Unauthorized", r#"{"error":{"message":"no"}}"#)
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: \
                     {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Self(format!("http://{address}/v1"))
    }

    /// Adds it as `local` with `key` on standard input.
    pub fn add(&self, home: &Home, key: &str, more: &[&str]) -> Ran {
        let mut args = vec!["provider", "add", "openai_compatible", "--name", "local"];
        args.extend(["--base-url", self.0.as_str(), "--key-stdin"]);
        args.extend(more);
        let mut child = home
            .command(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "  {key}  ").unwrap();
        drop(stdin);
        let ran = Ran::of(child.wait_with_output().unwrap());
        assert!(!ran.stdout.contains(key), "{ran:?}");
        assert!(!ran.stderr.contains(key), "{ran:?}");
        ran
    }
}
