//! `speakmux check-config`: reads a configuration file, checks it and
//! prints either a report of what it will do or every problem it has.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use speakmux_core::config::{ConfigFiles, ProcessEnv, SecretSource, SecretsFile, WithSecrets};
#[cfg(test)]
use speakmux_providers::check::Problem;
use speakmux_providers::check::{self, Checked};
use speakmux_providers::registry::{self, Sides};

use crate::report::report;

/// The file that is checked when `--config` is absent: `config.toml` in the
/// current directory.
pub const DEFAULT_PATH: &str = "config.toml";

/// Checks the file at `path` and prints the outcome: the report on standard
/// output and exit code 0, or every problem on standard error, one per line,
/// and exit code 1. The path is printed as it was given.
pub fn run(path: &Path) -> ExitCode {
    let shown = path.display().to_string();
    let outcome = read(path, &shown).and_then(|text| {
        let secrets = secrets(path)?;
        let env = WithSecrets {
            env: &ProcessEnv,
            secrets: &secrets,
        };
        check(&text, &shown, &env)
    });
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

/// The text of the file at `path`, or the one problem that it could not be
/// read, with the path as `shown`. A directory is told apart before it is
/// read, because reading one fails with another error on each platform.
pub(crate) fn read(path: &Path, shown: &str) -> Result<String, Vec<String>> {
    if path.is_dir() {
        let problem =
            format!("{shown}: this is a directory; `--config <PATH>` names the file to check");
        return Err(vec![problem]);
    }
    std::fs::read_to_string(path).map_err(|error| vec![unreadable(shown, &error)])
}

/// The secrets file next to the configuration at `path` (none is an empty
/// one), or the one problem that it could not be read or is not private.
pub(crate) fn secrets(path: &Path) -> Result<SecretsFile, Vec<String>> {
    ConfigFiles::at(path)
        .secrets()
        .map_err(|error| vec![error.to_string()])
}

/// Checks `text`, the content of the file shown as `file`. The report says
/// of each variable whether `env` has it; no secret is resolved or printed.
///
/// # Errors
///
/// Returns every problem, in file order, each as `file:line:column:
/// message`: what [`speakmux_core::config::load`] refuses, and after that what the provider
/// registry refuses of a file that loads: a provider entry whose `kind` no
/// adapter has or whose `base_url` does not fit its kind, a model in the
/// `stt_models` or `tts_models` of an entry that the manifest of its kind
/// does not list for that side, and a target of a chain whose provider
/// cannot serve the kind of the chain. Then authentication on with no
/// gateway key listed, a problem of the file that
/// [`speakmux_core::config::Config::serving_problems`] finds. A problem without a place in the file
/// prints as `file: message`, before the others.
///
/// A gateway key or a credential whose variable `env` does not have is not
/// a problem, because the check may run on another machine than the
/// gateway: the report lists it as not set, and its last line says how many
/// of them `serve` would refuse to start on.
pub fn check(text: &str, file: &str, env: &dyn SecretSource) -> Result<String, Vec<String>> {
    check_with(text, file, env, &registry::sides)
}

/// [`check()`], with the sides each provider kind serves given by `sides` and
/// not read from the registry.
fn check_with(
    text: &str,
    file: &str,
    env: &dyn SecretSource,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Result<String, Vec<String>> {
    match check::check_with(text, file, env, sides) {
        Ok(Checked { config, unset, .. }) => Ok(report(&config, env, unset.len())),
        Err(problems) => Err(problems
            .iter()
            .map(|problem| problem.printed(file))
            .collect()),
    }
}

/// What the provider registry refuses of `config`, loaded from `text`, given
/// the sides of each kind by `sides`: [`check::file_problems`].
#[cfg(test)]
fn file_problems(
    config: &speakmux_core::config::Config,
    text: &str,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Vec<Problem> {
    check::file_problems(config, text, sides)
}

/// `problems` in file order, each printed as `file:line:column: message`,
/// or `file: message` when its place is not known; those come first.
#[cfg(test)]
fn printed(mut problems: Vec<Problem>, file: &str) -> Vec<String> {
    problems.sort_by_key(|problem| problem.position);
    problems
        .iter()
        .map(|problem| problem.printed(file))
        .collect()
}

/// The problem of a file that could not be read. The message of the
/// operating system differs between platforms, so a missing file, the
/// common case, has a message of its own, as a directory has.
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
