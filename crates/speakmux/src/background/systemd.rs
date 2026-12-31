//! A systemd user service. Its unit is written at each start, so that it
//! names the program that was used last.

use std::ops::Not as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{AtSignIn, Service, remove, run, write};

/// How much longer than the gateway systemd waits before it ends it, in
/// seconds.
const MARGIN: u64 = 5;

/// How often a unit that is about to end is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// Whether the user has a systemd that answers.
pub fn answers() -> bool {
    run("systemctl", &["--user", "show-environment"]).is_ok()
}

/// Whether the user's services go on without a session of theirs. One that
/// cannot be asked is taken to say so, because the answer only adds advice.
pub fn lingers() -> bool {
    let user = std::env::var("USER").unwrap_or_default();
    run("loginctl", &["show-user", &user, "--property=Linger"])
        .is_ok_and(|output| output.stdout.trim_ascii() == b"Linger=no")
        .not()
}

/// Writes the unit of `service` and starts it.
pub fn start(service: &Service, grace: u64) -> Result<(), String> {
    prepare(service, grace)?;
    // A gateway that has just stopped gives its lock back a moment before its
    // process is gone. Until then its unit is active, and starting an active
    // unit does nothing. This waits for the end.
    settle(service);
    // A unit that crashed too often is refused until it is reset; one that
    // did not has nothing to reset, which is an error to systemctl.
    let _ = run("systemctl", &["--user", "reset-failed", &unit(service)]);
    run("systemctl", &["--user", "start", &unit(service)]).map(drop)
}

/// Stops `service`, so that systemd does not start it again.
pub fn settle(service: &Service) {
    // One that systemd did not start is not there to stop.
    let _ = run("systemctl", &["--user", "stop", &unit(service)]);
}

/// Whether `service` starts with the user's session.
pub fn at_sign_in(service: &Service) -> AtSignIn {
    match run("systemctl", &["--user", "is-enabled", &unit(service)]) {
        Ok(_) => AtSignIn::On,
        Err(_) => AtSignIn::Off,
    }
}

/// Enables or disables `service`.
pub fn set_at_sign_in(service: &Service, on: bool, grace: u64) -> Result<(), String> {
    if on {
        prepare(service, grace)?;
        return run("systemctl", &["--user", "enable", &unit(service)]).map(drop);
    }
    if at_sign_in(service) == AtSignIn::Off {
        return Ok(());
    }
    run("systemctl", &["--user", "disable", &unit(service)]).map(drop)
}

/// Removes the unit of `service`, and says whether it is gone.
///
/// One that is active is given `patience` to end and is kept after that:
/// without its unit, systemd would not start it again after a crash.
pub fn clear(service: &Service, patience: Duration) -> Result<bool, String> {
    let path = path(service)?;
    if !path.exists() {
        return Ok(true);
    }
    let until = Instant::now() + patience;
    while !has_ended(service) {
        if Instant::now() >= until {
            return Ok(false);
        }
        std::thread::sleep(LOOK_EVERY);
    }
    // systemd goes on listing a unit that failed until it is reset.
    let _ = run("systemctl", &["--user", "reset-failed", &unit(service)]);
    remove(&path)?;
    run("systemctl", &["--user", "daemon-reload"]).map(|_| true)
}

/// Whether nothing of `service` runs or is about to. One that cannot be
/// asked is taken to run.
fn has_ended(service: &Service) -> bool {
    let unit = unit(service);
    run(
        "systemctl",
        &["--user", "show", "--property=ActiveState", &unit],
    )
    .is_ok_and(|output| {
        matches!(
            output.stdout.trim_ascii(),
            b"ActiveState=inactive" | b"ActiveState=failed"
        )
    })
}

/// Writes the unit of `service` and has systemd read it.
fn prepare(service: &Service, grace: u64) -> Result<(), String> {
    write(&path(service)?, &text(service, grace))?;
    run("systemctl", &["--user", "daemon-reload"]).map(drop)
}

/// Where the unit of `service` is.
fn path(service: &Service) -> Result<PathBuf, String> {
    let folder = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".config")))
        .ok_or("your home folder is not known, so no service can be written")?;
    Ok(folder.join("systemd/user").join(unit(service)))
}

fn unit(service: &Service) -> String {
    format!("{}.service", service.name)
}

/// The unit of `service`.
///
/// Exit code 1 is a gateway that refuses its settings or its address, which
/// starting it again does not mend.
fn text(service: &Service, grace: u64) -> String {
    // systemd expands no variable in the path of the program.
    let program = quoted(&service.program.display().to_string()).replace("$$", "$");
    let words: Vec<String> = std::iter::once(program)
        .chain(service.arguments().iter().map(|word| quoted(word)))
        .collect();
    let stop = grace.div_ceil(1_000) + MARGIN;
    format!(
        "# Written by `speakmux start`, which writes it again at each start.\n\
         [Unit]\n\
         Description=speakmux, a gateway for speech to text and text to speech\n\
         \n\
         [Service]\n\
         ExecStart={}\n\
         Restart=on-failure\n\
         RestartSec=2\n\
         RestartPreventExitStatus=1\n\
         TimeoutStopSec={stop}\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        words.join(" ")
    )
}

/// `word` as one word of `ExecStart`, with nothing in it for systemd to
/// expand.
fn quoted(word: &str) -> String {
    let mut quoted = String::with_capacity(word.len() + 2);
    quoted.push('"');
    for character in word.chars() {
        match character {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(character);
            }
            '%' | '$' => {
                quoted.push(character);
                quoted.push(character);
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::background::example;

    #[test]
    fn the_unit_names_the_program_and_its_settings_word_for_word() {
        let text = text(&example(), 10_000);
        let start = "ExecStart=\"/opt/zq bin/speakmux\" \"serve\" \"--background\" \"--config\" \
                     \"/home/zq/a & b/100%%/config.toml\"\n";
        assert!(text.contains(start), "{text}");
        assert!(text.contains("\nTimeoutStopSec=15\n"), "{text}");
        assert!(text.contains("\nRestartPreventExitStatus=1\n"), "{text}");
        assert!(text.contains("\nWantedBy=default.target\n"), "{text}");
    }

    #[test]
    fn nothing_in_a_path_is_expanded() {
        assert_eq!(quoted(r#"a"b\c%d$e"#), r#""a\"b\\c%%d$$e""#);
    }
}
