//! `speakmux stop`: ends the gateway that runs with a settings file.

use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use speakmux_server::admin::STOP;
use tokio::time::{Instant, sleep};

use crate::background::{Manager, Service};
use crate::gateway::{Gateway, cannot_look, seen_answering, unreachable};
use crate::outcome::{run as run_command, say};
use crate::running::{RunNote, Seen, look};

/// How long the gateway may take to end after the time it gives requests in
/// progress.
const MARGIN: Duration = Duration::from_secs(5);

/// How often the lock is looked at meanwhile.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// After how long the command says what it waits for.
const SAY_AFTER: Duration = Duration::from_secs(1);

/// Stops the gateway that runs with the settings file `config`, and waits
/// until it has. With `force` it is ended at once, whatever it is doing.
/// One that does not run is not a problem.
pub fn run(config: &Path, force: bool) -> ExitCode {
    run_command(async {
        if force {
            at_once(config).await
        } else {
            in_order(config).await
        }
    })
}

/// Asks the gateway to stop, and waits for the requests in progress.
pub async fn in_order(config: &Path) -> Result<ExitCode, String> {
    let gateway = match seen_answering(config).await? {
        Seen::Stopped(_) => return Ok(nothing_to_stop()),
        Seen::Running(Some(RunNote {
            reach: Some(reach), ..
        })) => Gateway::at(reach)?,
        Seen::Running(_) => {
            return Err(format!(
                "{}; `speakmux stop --force` ends it at once",
                unreachable(config)
            ));
        }
    };
    let answer = gateway
        .post(STOP, None)
        .await
        .map_err(|problem| format!("{problem}; `speakmux stop --force` ends it at once"))?;
    let grace = Duration::from_millis(answer["shutdown_grace_ms"].as_u64().unwrap_or_default());
    if !stopped_within(config, SAY_AFTER).await? {
        say(&format!(
            "Waiting up to {} s for requests in progress...",
            grace.as_secs().max(1)
        ));
        if !stopped_within(config, grace + MARGIN).await? {
            return Err(
                "speakmux is still running; `speakmux stop --force` ends it at once".to_owned(),
            );
        }
    }
    say("speakmux has stopped.");
    Ok(ExitCode::SUCCESS)
}

/// Ends the process of the gateway.
async fn at_once(config: &Path) -> Result<ExitCode, String> {
    let background = matches!(look(config), Ok(Seen::Running(Some(note))) if note.background);
    // The process number is used only while the lock says that a gateway
    // runs. A gateway replaces the note that a crash left as soon as it has
    // the lock, so a number that stands for a moment is its own and not that
    // of a process which is gone.
    let Some(first) = running_process(config)? else {
        return Ok(nothing_to_stop());
    };
    sleep(LOOK_EVERY).await;
    let Some(pid) = running_process(config)? else {
        return Ok(nothing_to_stop());
    };
    if pid != first {
        return Err("speakmux has only just started; try again".to_owned());
    }
    let ended = kill(pid)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if background && let Ok(service) = Service::of(config) {
        // Otherwise it looks like a crash, and it is started again.
        Manager::found().settle(&service);
    }
    if !stopped_within(config, MARGIN).await? {
        let why = match ended {
            Err(error) => format!(": {error}"),
            Ok(_) => String::new(),
        };
        return Err(format!("speakmux (process {pid}) could not be ended{why}"));
    }
    // It could not remove its own note.
    crate::running::forget(config);
    say("speakmux was ended at once. Requests in progress were cut off.");
    Ok(ExitCode::SUCCESS)
}

/// The process of the gateway that runs with `config`, or `None`.
fn running_process(config: &Path) -> Result<Option<u32>, String> {
    match look(config).map_err(|error| cannot_look(config, &error))? {
        Seen::Stopped(_) => Ok(None),
        Seen::Running(Some(note)) => Ok(Some(note.pid)),
        Seen::Running(None) => Err(unreachable(config)),
    }
}

/// The command that ends the process `pid` at once.
fn kill(pid: u32) -> Command {
    let pid = pid.to_string();
    if cfg!(windows) {
        let mut command = Command::new("taskkill");
        command.args(["/F", "/PID", &pid]);
        command
    } else {
        let mut command = Command::new("kill");
        command.args(["-KILL", &pid]);
        command
    }
}

fn nothing_to_stop() -> ExitCode {
    say("speakmux is not running.");
    ExitCode::SUCCESS
}

/// Whether the gateway of `config` has ended, looked at for `time` at most.
async fn stopped_within(config: &Path, time: Duration) -> Result<bool, String> {
    let until = Instant::now() + time;
    loop {
        match look(config).map_err(|error| cannot_look(config, &error))? {
            Seen::Stopped(_) => return Ok(true),
            Seen::Running(_) if Instant::now() >= until => return Ok(false),
            Seen::Running(_) => sleep(LOOK_EVERY).await,
        }
    }
}
