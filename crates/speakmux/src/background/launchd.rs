//! A launchd agent on macOS.
//!
//! launchd starts every agent whose file is in `~/Library/LaunchAgents` when
//! the user signs in. So the file is kept there only while starting at
//! sign-in is on, and next to the settings file otherwise.

use std::path::PathBuf;
use std::time::Duration;

use super::{AtSignIn, Service, remove, run, write};

/// How much longer than the gateway launchd waits before it ends it, in
/// seconds.
const MARGIN: u64 = 5;

/// How many files the gateway may have open: each connection is one, and
/// macOS allows 256 on its own.
const OPEN_FILES: u32 = 4_096;

/// How often and how many times an agent is loaded: launchd takes a moment to
/// forget the last one of the same name.
const TRY_EVERY: Duration = Duration::from_millis(200);
const TRIES: u32 = 15;

/// Writes the agent of `service` and starts it.
pub fn start(service: &Service, grace: u64) -> Result<(), String> {
    let path = if at_sign_in(service) == AtSignIn::On {
        sign_in_path(service)?
    } else {
        own_path(service)
    };
    write(&path, &text(service, grace))?;
    settle(service);
    let domain = domain()?;
    let path = path.display().to_string();
    let mut tries = 0;
    loop {
        // `RunAtLoad` starts it as soon as it is loaded.
        match run("launchctl", &["bootstrap", &domain, &path]) {
            Ok(_) => return Ok(()),
            Err(problem) if tries >= TRIES => return Err(problem),
            Err(_) => {
                tries += 1;
                std::thread::sleep(TRY_EVERY);
            }
        }
    }
}

/// Makes launchd forget `service`, so that it does not start it again.
pub fn settle(service: &Service) {
    if let Ok(domain) = domain() {
        // One that is not loaded has nothing to forget.
        let _ = run(
            "launchctl",
            &["bootout", &format!("{domain}/{}", label(service))],
        );
    }
}

/// Whether the agent of `service` is where launchd looks at sign-in.
pub fn at_sign_in(service: &Service) -> AtSignIn {
    match sign_in_path(service) {
        Ok(path) if path.exists() => AtSignIn::On,
        _ => AtSignIn::Off,
    }
}

/// Puts the agent of `service` where launchd looks at sign-in, or takes it
/// away. A gateway that runs goes on.
pub fn set_at_sign_in(service: &Service, on: bool, grace: u64) -> Result<(), String> {
    let path = sign_in_path(service)?;
    if on {
        write(&path, &text(service, grace))
    } else {
        remove(&path)
    }
}

/// The user's own part of launchd.
fn domain() -> Result<String, String> {
    let output = run("id", &["-u"])?;
    Ok(format!(
        "gui/{}",
        String::from_utf8_lossy(&output.stdout).trim()
    ))
}

fn label(service: &Service) -> String {
    format!("io.github.parekh-akhil.{}", service.name)
}

fn sign_in_path(service: &Service) -> Result<PathBuf, String> {
    let user = std::env::home_dir()
        .ok_or("your home folder is not known, so no agent can be written there")?;
    let file = format!("{}.plist", label(service));
    Ok(user.join("Library/LaunchAgents").join(file))
}

fn own_path(service: &Service) -> PathBuf {
    service.folder().join(format!("{}.plist", label(service)))
}

/// The property list of `service`.
///
/// `KeepAlive` with `Crashed` starts it again only after a crash, not after
/// an orderly stop or settings that it refuses.
fn text(service: &Service, grace: u64) -> String {
    let words: String = std::iter::once(service.program.display().to_string())
        .chain(service.arguments())
        .map(|word| format!("    <string>{}</string>\n", escaped(&word)))
        .collect();
    let stop = grace.div_ceil(1_000) + MARGIN;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- Written by `speakmux start`, which writes it again at each start. -->
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
{words}  </array>
  <key>WorkingDirectory</key>
  <string>{folder}</string>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict>
    <key>Crashed</key>
    <true/>
  </dict>
  <key>ExitTimeOut</key>
  <integer>{stop}</integer>
  <key>SoftResourceLimits</key>
  <dict>
    <key>NumberOfFiles</key>
    <integer>{OPEN_FILES}</integer>
  </dict>
</dict>
</plist>
"#,
        label = escaped(&label(service)),
        folder = escaped(&service.folder().display().to_string()),
    )
}

/// `text` as the content of an XML element.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::background::example;

    #[test]
    fn the_agent_names_the_program_and_its_settings_word_for_word() {
        let text = text(&example(), 1_500);
        for part in [
            "<string>io.github.parekh-akhil.speakmux</string>",
            "    <string>/opt/zq bin/speakmux</string>\n    <string>serve</string>\n    \
             <string>--background</string>\n    <string>--config</string>\n    \
             <string>/home/zq/a &amp; b/100%/config.toml</string>\n  </array>",
            "<string>/home/zq/a &amp; b/100%</string>",
            "<integer>7</integer>",
        ] {
            assert!(text.contains(part), "`{part}` in {text}");
        }
    }
}
