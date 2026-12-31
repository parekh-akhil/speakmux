//! End-to-end checks of the gateway in the background: `start`, `restart`,
//! `logs` and `autostart`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use std::io::{BufRead as _, BufReader};
use std::net::TcpListener;
use std::process::{Output, Stdio};

use home_common::{CONFIG, Home};

/// Ends the gateway of a test, whatever happens in it.
struct Ended<'a>(&'a Home);

impl Drop for Ended<'_> {
    fn drop(&mut self) {
        let _ = self.0.command(&["stop", "--force"]).output();
    }
}

fn write(home: &Home, config: &str) {
    std::fs::write(home.path("config.toml"), config).unwrap();
}

#[test]
fn a_gateway_starts_in_the_background_and_logs_to_a_file() {
    let home = Home::new();
    let none = home.run(&["logs"]);
    assert_eq!(none.code, Some(1));
    assert!(none.stderr.contains("no log yet"), "{none:?}");

    let _ended = Ended(&home);
    // `run` reads the output to its end, so this also shows that the gateway
    // does not hold on to it.
    let started = home.run(&["start"]);
    assert_eq!(started.code, Some(0), "{started:?}");
    let status = home.status();
    assert_eq!(status["state"], "running");
    assert_eq!(status["background"], true);
    let url = status["url"].as_str().unwrap();
    assert!(started.stdout.contains(url), "{started:?}");
    assert!(started.stdout.contains("/setup#code="), "{started:?}");

    let again = home.run(&["start"]);
    assert_eq!(again.code, Some(0));
    assert!(again.stdout.contains("already runs at"), "{again:?}");
    assert_eq!(home.status()["pid"], status["pid"]);

    let logs = home.run(&["logs"]);
    assert_eq!(logs.code, Some(0));
    assert!(logs.stdout.contains("is listening"), "{logs:?}");
    assert!(!logs.stdout.contains("code="), "{logs:?}");
    let last = home.run(&["logs", "--lines", "1"]);
    assert_eq!(last.stdout.lines().count(), 1, "{last:?}");

    let stopped = home.run(&["stop"]);
    assert_eq!(stopped.code, Some(0), "{stopped:?}");
    assert_eq!(home.status()["state"], "stopped");
    assert_eq!(home.status()["ended_unexpectedly"], false);
}

#[test]
fn a_followed_log_goes_on() {
    let home = Home::new();
    let _ended = Ended(&home);
    assert_eq!(home.run(&["start"]).code, Some(0));
    let mut follow = home
        .command(&["logs", "--follow", "--lines", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(follow.stdout.take().unwrap()).lines();
    // Each `status` is logged, so a line comes once the log is followed.
    let line = std::thread::scope(|scope| {
        let first = scope.spawn(move || lines.next());
        while !first.is_finished() {
            home.status();
        }
        first.join().unwrap().unwrap().unwrap()
    });
    let _ = follow.kill();
    let _ = follow.wait();
    assert!(line.contains("/admin/api/"), "{line}");
}

#[test]
fn what_keeps_it_from_starting_is_printed() {
    let home = Home::new();
    let _ended = Ended(&home);

    write(&home, "[server]\nzq = 1\n");
    let wrong = home.run(&["start"]);
    assert_eq!(wrong.code, Some(1));
    assert!(wrong.stderr.contains("config.toml:2:1"), "{wrong:?}");
    assert!(!home.path("logs").exists(), "nothing was started");

    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    write(&home, &format!("[server]\nlisten = \"{address}\"\n"));
    let refused = home.run(&["start"]);
    assert_eq!(refused.code, Some(1), "{refused:?}");
    assert!(refused.stderr.contains(&address), "{refused:?}");
    let status = home.status();
    let failed = status["start_failed"].as_str().unwrap();
    assert!(failed.contains(&address), "{status}");
    assert!(home.run(&["logs"]).stdout.contains(&address));

    write(&home, CONFIG);
    assert_eq!(home.run(&["start"]).code, Some(0));
    assert_eq!(home.run(&["stop"]).code, Some(0));
    assert_eq!(home.status()["start_failed"], serde_json::Value::Null);
}

#[test]
fn settings_that_need_the_terminal_are_refused() {
    let home = Home::new();
    let config =
        format!("{CONFIG}\n[providers.groq]\nkind = \"groq\"\ncredentials = [\"env:ZQ_KEY\"]\n");
    write(&home, &config);
    for command in [&["start"][..], &["restart"], &["autostart", "on"]] {
        let ran = home
            .command(command)
            .env("ZQ_KEY", "zq-secret")
            .output()
            .unwrap();
        let said = text(&ran);
        assert_eq!(ran.status.code(), Some(1), "{said}");
        assert!(said.contains("ZQ_KEY"), "{said}");
        assert!(said.contains("secrets.toml"), "{said}");
        assert!(!said.contains("zq-secret"), "{said}");
    }
    assert_eq!(home.status()["state"], "stopped");
}

#[test]
fn a_restart_never_ends_a_gateway_for_nothing() {
    let home = Home::new();
    let _ended = Ended(&home);
    let started = home.run(&["restart"]);
    assert_eq!(started.code, Some(0), "{started:?}");
    let first = home.status()["pid"].clone();

    write(&home, "[server]\nzq = 1\n");
    assert_eq!(home.run(&["restart"]).code, Some(1));
    assert_eq!(home.status()["pid"], first);

    write(&home, CONFIG);
    assert_eq!(home.run(&["restart"]).code, Some(0));
    assert_eq!(home.status()["state"], "running");
    assert_ne!(home.status()["pid"], first);
    assert_eq!(home.run(&["stop"]).code, Some(0));

    let serving = home.serve();
    let refused = home.run(&["restart"]);
    assert_eq!(refused.code, Some(1));
    assert!(refused.stderr.contains("in a terminal"), "{refused:?}");
    assert_eq!(home.status()["pid"], serving.0.id());
    assert_eq!(home.status()["background"], false);
}

/// The one test that uses the services of the system, and the list of startup
/// apps of Windows, so it runs on the machines of CI only. A Linux without a
/// systemd user session has a plain process here too, which starts at no
/// sign-in.
#[test]
fn the_system_runs_it_and_starts_it_at_sign_in() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let home = Home::new();
    let _ended = Ended(&home);
    let run = |args: &[&str]| {
        let ran = home
            .command(args)
            .env_remove("SPEAKMUX_SERVICE")
            .output()
            .unwrap();
        assert!(ran.status.success(), "{args:?}: {}", text(&ran));
        serde_json::from_slice::<serde_json::Value>(&ran.stdout).unwrap_or_default()
    };
    run(&["start"]);
    let first = run(&["status", "--json"]);
    assert_eq!(first["background"], true);
    if first["at_sign_in"].is_null() {
        assert_eq!(std::env::consts::OS, "linux", "{first}");
        run(&["stop"]);
        return;
    }
    assert_eq!(first["at_sign_in"], false);
    run(&["autostart", "on"]);
    let on = run(&["status", "--json"]);
    // It is taken back before anything is checked, so that nothing stays.
    run(&["autostart", "off"]);
    let off = run(&["status", "--json"]);
    assert_eq!(on["at_sign_in"], true);
    assert_eq!(off["at_sign_in"], false);
    assert_eq!(on["pid"], first["pid"]);
    // More than once, because the end of the last gateway and the start of the
    // next one are close together.
    let mut last = first["pid"].clone();
    for _ in 0..3 {
        run(&["restart"]);
        let next = run(&["status", "--json"])["pid"].clone();
        assert_ne!(next, last);
        last = next;
    }
    run(&["stop", "--force"]);
    // A manager that took this for a crash would have started it by now.
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert_eq!(home.status()["state"], "stopped");
    // Straight after a stop, when the process may not be gone yet.
    run(&["start"]);
    run(&["stop"]);
    run(&["autostart", "off"]);
    #[cfg(target_os = "linux")]
    assert_eq!(units(&user_config(), &home), Vec::<String>::new());
}

/// The folder of the user's own settings, where systemd looks.
#[cfg(target_os = "linux")]
fn user_config() -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map_or_else(
        || std::env::home_dir().unwrap().join(".config"),
        std::path::PathBuf::from,
    )
}

/// The systemd units in `config` that run the gateway of `home`.
#[cfg(target_os = "linux")]
fn units(config: &std::path::Path, home: &Home) -> Vec<String> {
    let settings = home.path("config.toml").display().to_string();
    let Ok(files) = std::fs::read_dir(config.join("systemd/user")) else {
        return Vec::new();
    };
    files
        .map(|file| file.unwrap().path())
        .filter(|path| std::fs::read_to_string(path).is_ok_and(|text| text.contains(&settings)))
        .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
        .collect()
}

/// With a stand-in for `systemctl` that says the state in a file.
#[cfg(target_os = "linux")]
#[test]
fn the_service_file_goes_with_autostart_off_unless_the_gateway_runs() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = Home::new();
    let bin = home.path("bin");
    std::fs::create_dir(&bin).unwrap();
    let systemctl = bin.join("systemctl");
    std::fs::write(
        &systemctl,
        "#!/bin/sh\ncase \"$2\" in\nshow) echo \"ActiveState=$(cat \"$ZQ_STATE\")\" ;;\n\
         is-enabled) exit 1 ;;\nesac\n",
    )
    .unwrap();
    std::fs::set_permissions(&systemctl, std::fs::Permissions::from_mode(0o755)).unwrap();
    let search = std::env::join_paths(
        std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let autostart = |word: &str, state: &str| {
        std::fs::write(home.path("state"), state).unwrap();
        let ran = home
            .command(&["autostart", word])
            .env_remove("SPEAKMUX_SERVICE")
            .env("PATH", &search)
            .env("ZQ_STATE", home.path("state"))
            .env("XDG_CONFIG_HOME", home.path("xdg"))
            .output()
            .unwrap();
        assert!(ran.status.success(), "{}", text(&ran));
        text(&ran)
    };
    let left = || units(&home.path("xdg"), &home).len();

    for ended in ["inactive", "failed"] {
        autostart("on", "inactive");
        assert_eq!(left(), 1);
        // `activating` is also the wait before a start after a crash.
        for runs in ["active", "activating"] {
            let said = autostart("off", runs);
            assert!(said.contains("its service file stays"), "{said}");
            assert_eq!(left(), 1, "{runs}");
        }
        let said = autostart("off", ended);
        assert!(!said.contains("service file"), "{said}");
        assert_eq!(left(), 0, "{ended}");
    }
    // With nothing to remove it is no problem either.
    autostart("off", "inactive");
}

/// Closing the terminal sends `SIGHUP` to what it started.
#[cfg(unix)]
#[test]
fn it_goes_on_when_the_terminal_is_closed() {
    let home = Home::new();
    let _ended = Ended(&home);
    assert_eq!(home.run(&["start"]).code, Some(0));
    let pid = home.status()["pid"].to_string();
    let sent = std::process::Command::new("kill")
        .args(["-HUP", &pid])
        .status()
        .unwrap();
    assert!(sent.success());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(home.status()["pid"].to_string(), pid);
}

fn text(output: &Output) -> String {
    let text = [&output.stdout[..], &output.stderr[..]].concat();
    String::from_utf8(text).unwrap()
}
