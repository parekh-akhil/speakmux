//! `speakmux serve`: reads a configuration file and runs the gateway until
//! Ctrl+C, or exits at once on a second Ctrl+C.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use speakmux_core::config::{ProcessEnv, WithSecrets};
use speakmux_server::admin::{Admin, Opened, setup_link};
use speakmux_server::{ConfigFile, ServeError, check, serve_checked};

use crate::check_config::{read, secrets};
use crate::store;

/// The exit code of a process ended by a second Ctrl+C: 128 plus the number
/// of the interrupt signal, as shells report it.
pub const INTERRUPTED: i32 = 130;

/// Serves the configuration at `path` until Ctrl+C, with the secrets of the
/// process environment, and logs to standard error. Every problem that
/// stops it from starting is printed to standard error, one per line, as
/// `check-config` prints it, and the exit code is 1; after a stop on Ctrl+C
/// it is 0. A second Ctrl+C while it stops ends the process at once with
/// exit code [`INTERRUPTED`].
pub fn run(path: &Path) -> ExitCode {
    let shown = path.display().to_string();
    let outcome = read(path, &shown).and_then(|text| serve_text(&text, path, &shown));
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(problems) => {
            let lines: String = problems.iter().map(|line| format!("{line}\n")).collect();
            // Nothing more can be done when standard error is closed.
            let _ = io::stderr().lock().write_all(lines.as_bytes());
            ExitCode::FAILURE
        }
    }
}

/// Serves `text`, the content of the file at `path` shown as `file`, on a
/// runtime of its own. The configuration is checked first; then its store
/// is opened, and while no admin password is set the setup link is
/// printed to standard error.
fn serve_text(text: &str, path: &Path, file: &str) -> Result<(), Vec<String>> {
    let secrets = secrets(path)?;
    let env = WithSecrets {
        env: &ProcessEnv,
        secrets: &secrets,
    };
    let checked = check(ConfigFile { text, name: file }, &env).map_err(lines)?;
    let config = checked.config();
    let store = store::open(config, path, file).map_err(|problem| vec![problem])?;
    let Opened { admin, setup_code } =
        Admin::open(store, config.admin.allow_remote, Some(path.to_owned()))
            .map_err(|error| vec![format!("{file}: {error}")])?;
    if let Some(code) = setup_code {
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
    runtime
        .block_on(serve_checked(
            checked.with_admin(admin).reloads_with(Arc::new(ProcessEnv)),
            ctrl_c(),
        ))
        .map_err(lines)
}

/// The lines of an error that stopped the server.
fn lines(error: ServeError) -> Vec<String> {
    error.to_string().lines().map(str::to_owned).collect()
}

/// Completes on the first Ctrl+C, after which a second Ctrl+C ends the
/// process at once. When the signal cannot be listened for, that is logged
/// and the server runs until it is ended another way.
async fn ctrl_c() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::error!(%error, "Ctrl+C cannot be listened for; the server runs until it is ended");
        std::future::pending::<()>().await;
    }
    tracing::info!(
        "Ctrl+C: no new connection is taken, requests in progress are finished within \
         `shutdown_grace_ms`; Ctrl+C again to stop at once"
    );
    tokio::spawn(async {
        if tokio::signal::ctrl_c().await.is_ok() {
            tracing::warn!("Ctrl+C again: stopping at once");
            std::process::exit(INTERRUPTED);
        }
    });
}
