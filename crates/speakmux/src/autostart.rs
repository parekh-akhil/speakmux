//! `speakmux autostart`: whether the gateway starts when you sign in.

use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use crate::background::{Manager, Service};
use crate::outcome::{failed, say};
use crate::running::is_held;
use crate::start::checked;

/// How long the process of a gateway that has stopped may take to be gone.
const ENDS: Duration = Duration::from_secs(2);

/// Makes the gateway of the settings file `config` start at sign-in from now
/// on. The settings are checked first, as `start` checks them.
pub fn on(config: &Path) -> ExitCode {
    let manager = Manager::found();
    let set = checked(config)
        .and_then(|ready| manager.set_at_sign_in(ready.service(), true, ready.grace()));
    if let Err(problem) = set {
        return failed(&problem);
    }
    say("speakmux starts when you sign in. `speakmux autostart off` ends that.");
    if let Some(warning) = manager.ends_with_the_session() {
        say(warning);
    }
    ExitCode::SUCCESS
}

/// Makes it start no longer, and removes the service file that `start` left.
/// One that runs goes on, and keeps its file.
pub fn off(config: &Path) -> ExitCode {
    let manager = Manager::found();
    let cleared = Service::of(config).and_then(|service| {
        manager.set_at_sign_in(&service, false, 0)?;
        // A gateway gives its lock back a moment before its process is gone.
        let patience = match is_held(config) {
            Ok(false) => ENDS,
            _ => Duration::ZERO,
        };
        manager.clear(&service, patience)
    });
    match cleared {
        Ok(cleared) => {
            say("speakmux does not start when you sign in.");
            if !cleared {
                say(
                    "It runs now, so its service file stays. To remove that too, run `speakmux \
                     stop` and then this command again.",
                );
            }
            ExitCode::SUCCESS
        }
        Err(problem) => failed(&problem),
    }
}
