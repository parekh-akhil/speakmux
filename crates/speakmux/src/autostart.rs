//! `speakmux autostart`: whether the gateway starts when you sign in.

use std::path::Path;
use std::process::ExitCode;

use crate::background::{Manager, Service};
use crate::outcome::{failed, say};
use crate::start::checked;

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

/// Makes it start no longer. One that runs goes on.
pub fn off(config: &Path) -> ExitCode {
    let set =
        Service::of(config).and_then(|service| Manager::found().set_at_sign_in(&service, false, 0));
    match set {
        Ok(()) => {
            say("speakmux does not start when you sign in.");
            ExitCode::SUCCESS
        }
        Err(problem) => failed(&problem),
    }
}
