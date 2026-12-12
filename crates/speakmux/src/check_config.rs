//! `speakmux check-config`: reads a configuration file, checks it and
//! prints either a report of what it will do or every problem it has.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use speakmux_core::config::{Config, Position, ProcessEnv, SecretSource, load, provider_positions};
use speakmux_providers::registry;

use crate::report::report;

/// The file that is checked when `--config` is absent: `config.toml` in the
/// current directory.
pub const DEFAULT_PATH: &str = "config.toml";

/// Checks the file at `path` and prints the outcome: the report on standard
/// output and exit code 0, or every problem on standard error, one per line,
/// and exit code 1. The path is printed as it was given.
pub fn run(path: &Path) -> ExitCode {
    let shown = path.display().to_string();
    let outcome = std::fs::read_to_string(path)
        .map_err(|error| vec![unreadable(&shown, &error)])
        .and_then(|text| check(&text, &shown, &ProcessEnv));
    let printed = match &outcome {
        Ok(report) => io::stdout().lock().write_all(report.as_bytes()),
        Err(problems) => {
            let lines: String = problems
                .iter()
                .map(|problem| format!("{problem}\n"))
                .collect();
            io::stderr().lock().write_all(lines.as_bytes())
        }
    };
    // Output that could not be written (a closed pipe) is a failure too.
    if outcome.is_ok() && printed.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Checks `text`, the content of the file shown as `file`. The report says
/// of each variable whether `env` has it; no secret is read.
///
/// # Errors
///
/// Returns every problem, in file order, each as `file:line:column:
/// message`: what [`load`] refuses, and after that a provider entry whose
/// `kind` no adapter has or whose `base_url` does not fit its kind.
pub fn check(text: &str, file: &str, env: &dyn SecretSource) -> Result<String, Vec<String>> {
    let config = load(text, file).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.to_string())
            .collect::<Vec<_>>()
    })?;
    let problems = provider_problems(&config, text, file);
    if problems.is_empty() {
        Ok(report(&config, env))
    } else {
        Err(problems)
    }
}

/// What the provider registry refuses of the provider entries, which
/// [`load`] does not check: each problem at the place where the name of its
/// entry is written, in file order.
fn provider_problems(config: &Config, text: &str, file: &str) -> Vec<String> {
    let positions = provider_positions(text);
    let mut problems: Vec<(Option<Position>, String)> = config
        .providers
        .iter()
        .filter_map(|(name, entry)| {
            let error = registry::check(&entry.kind, entry.base_url.as_ref()).err()?;
            let message = format!("provider `{name}`: {}", error.message());
            Some((positions.get(name).copied(), message))
        })
        .collect();
    problems.sort_by_key(|(position, _)| *position);
    let line = |(position, message): (Option<Position>, String)| match position {
        Some(at) => format!("{file}:{}:{}: {message}", at.line, at.column),
        None => format!("{file}: {message}"),
    };
    problems.into_iter().map(line).collect()
}

/// The problem of a file that could not be read. The message of the
/// operating system differs between platforms, so a missing file, the
/// common case, has a message of its own.
fn unreadable(file: &str, error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => {
            format!("{file}: no such file; `--config <PATH>` names the file to check")
        }
        io::ErrorKind::InvalidData => format!("{file}: the file is not valid UTF-8 text"),
        _ => format!("{file}: the file could not be read: {error}"),
    }
}

#[cfg(test)]
#[path = "check_config_tests.rs"]
mod tests;
