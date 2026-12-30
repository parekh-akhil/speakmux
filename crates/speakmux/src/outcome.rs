//! What the commands that talk to a running gateway share: a runtime for
//! one command, and how it prints and ends.

use std::future::Future;
use std::io::{self, Write as _};
use std::pin::Pin;
use std::process::ExitCode;

use crate::running::now;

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
    run_boxed(Box::pin(command))
}

/// One runtime for every command: without the box, the compiler makes a copy
/// of all of this for each of them: 0.7 MB in a program of 20.
fn run_boxed(command: Pin<Box<dyn Future<Output = Result<ExitCode, String>> + '_>>) -> ExitCode {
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

/// `value` as JSON to read.
pub fn pretty(value: &serde_json::Value) -> String {
    format!("{value:#}")
}

/// How long ago `at` was, in seconds since 1970, in words.
pub fn ago(at: u64) -> String {
    match now().saturating_sub(at) {
        0..60 => "just now".to_owned(),
        since => format!("{} ago", lasted(since)),
    }
}

/// `seconds` in its two largest units, such as `2 h 5 min`.
pub fn lasted(seconds: u64) -> String {
    let (days, hours) = (seconds / 86_400, seconds / 3_600 % 24);
    let (minutes, rest) = (seconds / 60 % 60, seconds % 60);
    match (days, hours, minutes) {
        (0, 0, 0) => format!("{rest} s"),
        (0, 0, _) => format!("{minutes} min"),
        (0, _, _) => format!("{hours} h {minutes} min"),
        _ => format!("{days} d {hours} h"),
    }
}
