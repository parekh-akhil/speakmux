//! What the commands that talk to a running gateway share: a runtime for
//! one command, and how it prints and ends.

use std::future::Future;
use std::io::{self, Write as _};
use std::process::ExitCode;

/// Prints `text` and a line end on standard output.
pub fn say(text: &str) {
    // Nothing more can be done when standard output is closed.
    let _ = writeln!(io::stdout().lock(), "{text}");
}

/// Prints `problem` on standard error and gives exit code 1.
pub fn failed(problem: &str) -> ExitCode {
    let _ = writeln!(io::stderr().lock(), "{problem}");
    ExitCode::FAILURE
}

/// Runs the one command `command` to its end. A problem is printed on
/// standard error, with exit code 1.
pub fn run(command: impl Future<Output = Result<ExitCode, String>>) -> ExitCode {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    match runtime {
        Ok(runtime) => runtime
            .block_on(command)
            .unwrap_or_else(|problem| failed(&problem)),
        Err(error) => failed(&format!("the command could not start: {error}")),
    }
}
