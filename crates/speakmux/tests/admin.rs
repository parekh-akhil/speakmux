//! The admin of the web page from the command line: the setup link `serve`
//! prints while no password is set, and `admin reset-password`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};

/// A configuration that serves with no provider, on a port the system
/// chooses, with authentication off.
const CONFIG: &str = "[server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\nenabled = false\n";

fn reset(dir: &Path, password: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_speakmux"))
        .args(["admin", "reset-password", "--config", "config.toml"])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{password}\n").as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn serve_prints_the_setup_link_once_while_no_password_is_set() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config.toml"), CONFIG).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_speakmux"))
        .args(["serve", "--config", "config.toml"])
        .current_dir(dir.path())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut link = None;
    let mut line = String::new();
    while stderr.read_line(&mut line).unwrap() > 0 {
        if let Some(found) = line.trim().strip_prefix("http://") {
            link = Some(found.to_owned());
        }
        if line.contains("speakmux is listening") {
            break;
        }
        line.clear();
    }
    child.kill().unwrap();
    child.wait().unwrap();

    let link = link.expect("a setup link");
    let (address, code) = link.split_once("/setup#code=").unwrap();
    assert_eq!(address, "127.0.0.1:0");
    assert_eq!(code.len(), 32);
    assert!(code.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert!(
        dir.path().join("speakmux.db").exists(),
        "the store is made next to the file"
    );
}

#[test]
fn reset_password_stores_the_hash_of_the_new_password() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config.toml"), CONFIG).unwrap();

    let done = reset(dir.path(), "correct horse battery staple");

    assert_eq!(
        done.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(
        String::from_utf8(done.stdout)
            .unwrap()
            .contains("password is set")
    );
    let store = speakmux_store::Store::open(&dir.path().join("speakmux.db")).unwrap();
    let hash = store.password().unwrap().unwrap();
    assert!(hash.starts_with("$argon2id$"), "{hash}");
    assert!(!hash.contains("correct horse"));
}

#[test]
fn reset_password_refuses_a_weak_password_and_stores_nothing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config.toml"), CONFIG).unwrap();

    let refused = reset(dir.path(), "password1234");

    assert_eq!(refused.status.code(), Some(1));
    let stderr = String::from_utf8(refused.stderr).unwrap();
    assert!(stderr.contains("people try first"), "{stderr}");
    assert!(!dir.path().join("speakmux.db").exists());
}
