//! `speakmux serve`: reads a configuration file and runs the gateway until
//! Ctrl+C, or exits at once on a second Ctrl+C.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use speakmux_core::config::ProcessEnv;
use speakmux_server::{ConfigFile, serve};

use crate::check_config::read;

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
    let outcome = read(path, &shown).and_then(|text| serve_text(&text, &shown));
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

/// Serves `text`, the content of the file shown as `file`, on a runtime of
/// its own.
fn serve_text(text: &str, file: &str) -> Result<(), Vec<String>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| vec![format!("the server could not start its runtime: {error}")])?;
    // A subscriber may already be set, by a test harness for example; the
    // log then goes there.
    let _ = tracing_subscriber::fmt().with_writer(io::stderr).try_init();
    let file = ConfigFile { text, name: file };
    runtime
        .block_on(serve(file, &ProcessEnv, ctrl_c()))
        .map_err(|error| error.to_string().lines().map(str::to_owned).collect())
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
