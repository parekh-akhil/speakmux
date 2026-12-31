//! `speakmux serve`: reads a configuration file and runs the gateway until
//! Ctrl+C, SIGTERM or `speakmux stop`, or exits at once on a second signal.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use speakmux_core::config::{ProcessEnv, WithSecrets};
use speakmux_server::admin::{Admin, Opened, setup_link};
use speakmux_server::{Checked, ConfigFile, ServeError, app, check, run as run_server};

use crate::check_config::{read, secrets};
use crate::running::{Held, NotHeld, NotePath, RunNote, write_failure};
use crate::{local_models, log, store};

/// The exit code of a process ended by a second Ctrl+C: 128 plus the number
/// of the interrupt signal, as shells report it.
pub const INTERRUPTED: i32 = 130;

/// The exit code of a process ended by a second signal that is SIGTERM: 128
/// plus its number.
#[cfg(unix)]
const TERMINATED: i32 = 143;

/// Serves the configuration at `path` until Ctrl+C, with the secrets of the
/// process environment, and logs to standard error. Every problem that
/// stops it from starting is printed to standard error, one per line, as
/// `check-config` prints it, and the exit code is 1; after a stop on Ctrl+C,
/// SIGTERM or `speakmux stop` it is 0. A second signal while it stops ends
/// the process at once, with exit code [`INTERRUPTED`] for Ctrl+C.
///
/// In the `background` it logs to files instead, prints no setup link, goes
/// on when its terminal is closed, and leaves its problems for the command
/// that started it.
pub fn run(path: &Path, background: bool) -> ExitCode {
    let shown = path.display().to_string();
    let logs = if background {
        log::to_files(path).map_err(|problem| vec![problem])
    } else {
        Ok(())
    };
    let outcome = logs
        .and_then(|()| read(path, &shown))
        .and_then(|text| serve_text(&text, path, &shown, background));
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(problems) => {
            let lines: String = problems.iter().map(|line| format!("{line}\n")).collect();
            if background {
                write_failure(path, &lines);
                tracing::error!("speakmux did not start:\n{}", lines.trim_end());
            }
            // Nothing more can be done when standard error is closed.
            let _ = io::stderr().lock().write_all(lines.as_bytes());
            ExitCode::FAILURE
        }
    }
}

/// Serves `text`, the content of the file at `path` shown as `file`, on a
/// runtime of its own. The configuration is checked first; then the lock
/// that tells the other commands of this gateway is taken; then its store
/// is opened, and while no admin password is set the setup link is
/// printed to standard error.
fn serve_text(text: &str, path: &Path, file: &str, background: bool) -> Result<(), Vec<String>> {
    let secrets = secrets(path)?;
    let env = WithSecrets {
        env: &ProcessEnv,
        secrets: &secrets,
    };
    let checked = check(ConfigFile { text, name: file }, &env).map_err(lines)?;
    // It is let go after all that follows, so that the next gateway finds the
    // store closed.
    let held = take(path, file, background)?;
    let config = checked.config();
    let store = store::open(config, path, file).map_err(|problem| vec![problem])?;
    let Opened { admin, setup_code } = Admin::open_with(
        store,
        config.admin.allow_remote,
        Some(path.to_owned()),
        local_models::offered(),
    )
    .map_err(|error| vec![format!("{file}: {error}")])?;
    // The command that starts it in the background asks for a link itself.
    if let Some(code) = setup_code.filter(|_| !background) {
        let link = setup_link(&config.server.listen, &code);
        // The link is shown once, here, to whoever runs the gateway.
        let _ = writeln!(
            io::stderr().lock(),
            "No admin password is set yet. To choose one, open this link in a browser on this \
             computer; it works once, within an hour:\n\n    {link}\n"
        );
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| vec![format!("the server could not start its runtime: {error}")])?;
    // A subscriber may already be set, by a test harness for example; the
    // log then goes there.
    let _ = tracing_subscriber::fmt().with_writer(io::stderr).try_init();
    let checked = checked
        .with_admin(admin.clone())
        .reloads_with(Arc::new(ProcessEnv));
    let served = runtime.block_on(serve(checked, &admin, held.as_ref(), background));
    admin.halt_downloads();
    served.map_err(lines)
}

/// Takes the lock of the configuration at `path`, shown as `file`. A folder
/// nothing can be written to, as a read-only one in a container, is no
/// reason not to serve: the other commands then do not find this gateway.
fn take(path: &Path, file: &str, background: bool) -> Result<Option<Held>, Vec<String>> {
    match Held::take(path, background) {
        Ok(held) => Ok(Some(held)),
        Err(NotHeld::Taken(note)) => Err(vec![already_running(file, note.as_ref())]),
        Err(NotHeld::Io(error)) => {
            let _ = writeln!(
                io::stderr().lock(),
                "{file}: `speakmux status`, `stop` and `web` will not find this gateway, because \
                 nothing could be written next to the file: {error}"
            );
            Ok(None)
        }
    }
}

/// The problem of a second gateway with the same file.
fn already_running(file: &str, note: Option<&RunNote>) -> String {
    let at = note
        .and_then(|note| note.reach.as_ref())
        .map_or_else(String::new, |reach| format!(" at http://{}", reach.address));
    format!("{file}: speakmux already runs with this file{at}; `speakmux stop` stops it")
}

/// Serves `checked` until it is asked to stop. Once it can answer, `held`
/// says how the other commands reach it.
async fn serve(
    checked: Checked,
    admin: &Admin,
    held: Option<&Held>,
    background: bool,
) -> Result<(), ServeError> {
    if background {
        outlive_the_terminal();
    }
    let mut signals = Signals::listen();
    let listener = checked.bind().await?;
    let state = tokio::select! {
        ready = checked.ready() => ready?,
        // Nothing is in progress yet, so there is nothing to wait for.
        signal = signals.next() => {
            tracing::info!("{}: stopped before it was ready", signal.name);
            return Ok(());
        }
    };
    if let (Some(held), Ok(address)) = (held, listener.local_addr()) {
        let told = match admin.take_commands(address) {
            Some(key) => held.answers(address, key),
            None => Err(io::Error::other("the system gave no random bytes")),
        };
        if let Err(error) = told {
            tracing::warn!(%error, "`speakmux status`, `stop` and `web` cannot reach this gateway");
        }
    }
    let note = held.map(Held::note);
    let stop = asked_to_stop(signals, admin.clone(), note);
    run_server(listener, app(state.clone()), state.server(), stop).await;
    state.send_last_metrics().await;
    Ok(())
}

/// Makes this process go on when the terminal that started it is closed.
fn outlive_the_terminal() {
    // Once the signal has been listened for, it does not end the process any
    // more, whether or not somebody still listens.
    #[cfg(unix)]
    if let Err(error) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()) {
        tracing::warn!(%error, "closing the terminal will end this gateway");
    }
}

/// The lines of an error that stopped the server.
fn lines(error: ServeError) -> Vec<String> {
    error.to_string().lines().map(str::to_owned).collect()
}

/// Completes on the first signal or when a command asks for a stop. After
/// that a signal ends the process at once, and `note` with it.
async fn asked_to_stop(mut signals: Signals, admin: Admin, note: Option<NotePath>) {
    let who = tokio::select! {
        signal = signals.next() => signal.name,
        () = admin.stop_asked() => "speakmux stop",
    };
    tracing::info!(
        "{who}: no new connection is taken, requests in progress are finished within \
         `shutdown_grace_ms`; Ctrl+C stops at once"
    );
    tokio::spawn(async move {
        let signal = signals.next().await;
        tracing::warn!("{}: stopping at once", signal.name);
        if let Some(note) = note {
            note.remove();
        }
        std::process::exit(signal.exit_code);
    });
}

/// A signal that asks the gateway to stop.
struct Signal {
    name: &'static str,
    /// The exit code when it is the second one.
    exit_code: i32,
}

/// The signals that ask the gateway to stop: Ctrl+C, and on Unix SIGTERM,
/// which `docker stop`, systemd and launchd send. Listening begins with
/// [`Signals::listen`].
struct Signals {
    #[cfg(unix)]
    terminate: Option<tokio::signal::unix::Signal>,
}

impl Signals {
    /// Listens for the signals. One that cannot be listened for is logged.
    fn listen() -> Self {
        Self {
            #[cfg(unix)]
            terminate: tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .inspect_err(|error| tracing::error!(%error, "SIGTERM cannot be listened for"))
                .ok(),
        }
    }

    /// The next signal.
    async fn next(&mut self) -> Signal {
        #[cfg(unix)]
        if let Some(terminate) = &mut self.terminate {
            return tokio::select! {
                signal = interrupted() => signal,
                Some(()) = terminate.recv() => Signal {
                    name: "SIGTERM",
                    exit_code: TERMINATED,
                },
            };
        }
        interrupted().await
    }
}

/// Completes on Ctrl+C. When it cannot be listened for, that is logged and
/// this never completes.
async fn interrupted() -> Signal {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::error!(%error, "Ctrl+C cannot be listened for; the server runs until it is ended");
        std::future::pending::<()>().await;
    }
    Signal {
        name: "Ctrl+C",
        exit_code: INTERRUPTED,
    }
}
