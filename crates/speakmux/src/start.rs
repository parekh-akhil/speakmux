//! `speakmux start` and `speakmux restart`: the gateway in the background.

use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use speakmux_core::config::{Config, ProcessEnv, WithSecrets};
use speakmux_server::{ConfigFile, check};
use tokio::time::{Instant, sleep};

use crate::background::{Manager, Service};
use crate::check_config::{read, secrets};
use crate::gateway::{Gateway, cannot_look, seen_answering, unreachable};
use crate::outcome::{run as run_command, say};
use crate::running::{RunNote, Seen, failure, forget_failure, look};
use crate::{log, stop, web};

/// How long a gateway that was started may take to show itself.
const APPEARS: Duration = Duration::from_secs(10);

/// How long it may take until it answers: it asks the providers for their
/// voices first.
const ANSWERS: Duration = Duration::from_secs(60);

/// How often it is looked for.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// Starts the gateway of the settings file `config` in the background, and
/// waits until it answers. One that runs already is not a problem.
pub fn run(config: &Path) -> ExitCode {
    run_command(async {
        if let Seen::Running(note) = seen_answering(config).await? {
            let note = note.ok_or_else(|| unreachable(config))?;
            let at = note
                .reach
                .map_or_else(String::new, |reach| format!(" at http://{}", reach.address));
            let place = if note.background {
                ""
            } else {
                ", in a terminal"
            };
            say(&format!("speakmux already runs{at}{place}."));
            return Ok(ExitCode::SUCCESS);
        }
        start(config, checked(config)?).await
    })
}

/// Stops the gateway of the settings file `config` and starts it again in
/// the background. The settings are checked first, so that a mistake in them
/// does not end a gateway that works.
pub fn again(config: &Path) -> ExitCode {
    run_command(async {
        let seen = seen_answering(config).await?;
        if let Seen::Running(Some(note)) = &seen
            && !note.background
        {
            return Err(format!(
                "speakmux runs in a terminal, with `speakmux serve` (process {}), so only that \
                 terminal can start it again. `speakmux stop` and then `speakmux start` move it \
                 to the background.",
                note.pid
            ));
        }
        let ready = checked(config)?;
        if let Seen::Running(_) = seen {
            // It gives an exit code of its own, which is not this command's.
            let _ = stop::in_order(config).await?;
        }
        start(config, ready).await
    })
}

/// A gateway whose settings were checked, ready to be started.
pub struct Ready {
    service: Service,
    /// `shutdown_grace_ms`.
    grace: u64,
}

impl Ready {
    /// The gateway.
    pub fn service(&self) -> &Service {
        &self.service
    }

    /// The milliseconds that it gives requests in progress.
    pub fn grace(&self) -> u64 {
        self.grace
    }
}

/// Checks the settings file `config` as `serve` does, and that a gateway in
/// the background has all it names.
///
/// # Errors
///
/// Every problem, one per line.
pub fn checked(config: &Path) -> Result<Ready, String> {
    let shown = config.display().to_string();
    let problems = |lines: Vec<String>| lines.join("\n");
    let text = read(config, &shown).map_err(problems)?;
    let secrets = secrets(config).map_err(problems)?;
    let env = WithSecrets {
        env: &ProcessEnv,
        secrets: &secrets,
    };
    let file = ConfigFile {
        text: &text,
        name: &shown,
    };
    let checked = check(file, &env).map_err(|error| error.to_string())?;
    only_the_file(checked.config(), &shown)?;
    Ok(Ready {
        service: Service::of(config)?,
        grace: checked.config().server.shutdown_grace_ms,
    })
}

/// Refuses settings that name environment variables. One that is set in this
/// terminal is not there when the system starts the gateway, after a crash or
/// at the next sign-in.
fn only_the_file(config: &Config, file: &str) -> Result<(), String> {
    let names: Vec<_> = config.environment_variables().into_iter().collect();
    if names.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{file}: these keys come from environment variables, which a gateway in the background \
         does not have: {}.\n`speakmux provider import-keys` copies them from this terminal \
         into `secrets.toml`. `speakmux serve` runs with the variables of its terminal.",
        names.join(", ")
    ))
}

/// Starts the gateway of `ready` in the background and waits until it
/// answers. `None` when it needs longer than [`ANSWERS`].
///
/// # Errors
///
/// Every problem that kept it from starting, one per line.
pub async fn launch(config: &Path, ready: &Ready) -> Result<Option<Gateway>, String> {
    forget_failure(config);
    Manager::found().start(&ready.service, ready.grace)?;
    started(config).await?.reach.map(Gateway::at).transpose()
}

/// Starts a gateway and says where it is.
async fn start(config: &Path, ready: Ready) -> Result<ExitCode, String> {
    let Some(gateway) = launch(config, &ready).await? else {
        say("speakmux is still starting; `speakmux status` says when it answers.");
        return Ok(ExitCode::SUCCESS);
    };
    let url = gateway.url();
    say(&format!(
        "speakmux is running in the background at {url}\n  \
         Base URL   {url}/v1\n  \
         Web page   {url}/"
    ));
    if let Some(warning) = Manager::found().ends_with_the_session() {
        say(warning);
    }
    if let Some(link) = web::setup_link(&gateway).await? {
        say(&format!("\n{link}"));
    }
    Ok(ExitCode::SUCCESS)
}

/// The note of the gateway that was just started, once it answers or
/// [`ANSWERS`] is over.
async fn started(config: &Path) -> Result<RunNote, String> {
    let begun = Instant::now();
    let mut seen_at = begun;
    loop {
        let seen = look(config).map_err(|error| cannot_look(config, &error))?;
        let long = begun.elapsed() >= ANSWERS;
        match seen {
            Seen::Running(Some(note)) if note.reach.is_some() || long => return Ok(note),
            Seen::Running(None) if long => return Err(unreachable(config)),
            Seen::Running(_) => seen_at = Instant::now(),
            Seen::Stopped(_) => {
                if let Some(problems) = failure(config) {
                    return Err(problems.trim_end().to_owned());
                }
                if long || seen_at.elapsed() >= APPEARS {
                    return Err(format!(
                        "speakmux did not start. `speakmux logs` may say why, and `speakmux \
                         serve` runs it in this terminal. Its logs are in {}",
                        log::folder(config).display()
                    ));
                }
            }
        }
        sleep(LOOK_EVERY).await;
    }
}
