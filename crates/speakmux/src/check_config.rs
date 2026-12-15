//! `speakmux check-config`: reads a configuration file, checks it and
//! prints either a report of what it will do or every problem it has.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use speakmux_core::config::{
    ChainKind, Config, ConfigErrorKind, Position, ProcessEnv, ProviderEntry, SecretSource,
    TargetRef, load, model_positions, provider_positions, target_positions,
};
use speakmux_providers::registry::{self, RegistryErrorKind, Sides};

use crate::report::report;

/// The file that is checked when `--config` is absent: `config.toml` in the
/// current directory.
pub const DEFAULT_PATH: &str = "config.toml";

/// Checks the file at `path` and prints the outcome: the report on standard
/// output and exit code 0, or every problem on standard error, one per line,
/// and exit code 1. The path is printed as it was given.
pub fn run(path: &Path) -> ExitCode {
    let shown = path.display().to_string();
    let outcome = read(path, &shown).and_then(|text| check(&text, &shown, &ProcessEnv));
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

/// Checks `text`, the content of the file shown as `file`. The report says
/// of each variable whether `env` has it; no secret is resolved or printed.
///
/// # Errors
///
/// Returns every problem, in file order, each as `file:line:column:
/// message`: what [`load`] refuses, and after that what the provider
/// registry refuses of a file that loads: a provider entry whose `kind` no
/// adapter has or whose `base_url` does not fit its kind, a model in the
/// `stt_models` or `tts_models` of an entry that the manifest of its kind
/// does not list for that side, and a target of a chain whose provider
/// cannot serve the kind of the chain. Then authentication on with no
/// gateway key listed, a problem of the file that
/// [`Config::serving_problems`] finds. A problem without a place in the file
/// prints as `file: message`, before the others.
///
/// A gateway key or a credential whose variable `env` does not have is not
/// a problem, because the check may run on another machine than the
/// gateway: the report lists it as not set, and its last line says how many
/// of them `serve` would refuse to start on.
pub fn check(text: &str, file: &str, env: &dyn SecretSource) -> Result<String, Vec<String>> {
    check_with(text, file, env, &registry::sides)
}

/// A problem and where it is in the file, when that is known.
type Problem = (Option<Position>, String);

/// [`check`], with the sides each provider kind serves given by `sides` and
/// not read from the registry.
fn check_with(
    text: &str,
    file: &str,
    env: &dyn SecretSource,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Result<String, Vec<String>> {
    let config = load(text, file).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.to_string())
            .collect::<Vec<_>>()
    })?;
    let mut problems = file_problems(&config, text, sides);
    let (unset, serving): (Vec<_>, Vec<_>) = config
        .serving_problems(text, file, env)
        .into_iter()
        .partition(|error| error.kind == ConfigErrorKind::SecretNotSet);
    problems.extend(
        serving
            .into_iter()
            .map(|error| (error.position, error.message)),
    );
    if problems.is_empty() {
        return Ok(report(&config, env, unset.len()));
    }
    Err(printed(problems, file))
}

/// What the provider registry refuses of `config`, loaded from `text`: its
/// provider entries and their models, then the targets its chains cannot
/// use, given the sides of each kind by `sides`.
fn file_problems(
    config: &Config,
    text: &str,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Vec<Problem> {
    let mut problems = provider_problems(config, text);
    problems.extend(model_problems(config, text));
    problems.extend(side_problems(config, text, sides));
    problems
}

/// `problems` in file order, each printed as `file:line:column: message`,
/// or `file: message` when its place is not known; those come first.
fn printed(mut problems: Vec<Problem>, file: &str) -> Vec<String> {
    problems.sort_by_key(|(position, _)| *position);
    let line = |(position, message): Problem| match position {
        Some(at) => format!("{file}:{}:{}: {message}", at.line, at.column),
        None => format!("{file}: {message}"),
    };
    problems.into_iter().map(line).collect()
}

/// What the provider registry refuses of the provider entries, which
/// [`load`] does not check: each problem at the place where the name of its
/// entry is written.
fn provider_problems(config: &Config, text: &str) -> Vec<Problem> {
    let positions = provider_positions(text);
    let problem = |(name, entry): (&String, &ProviderEntry)| {
        let error = registry::check(&entry.kind, entry.base_url.as_ref()).err()?;
        let message = format!("provider `{name}`: {}", error.message());
        Some((positions.get(name).copied(), message))
    };
    config.providers.iter().filter_map(problem).collect()
}

/// The models of the provider entries that the registry refuses, each at
/// the place where it is written. An entry whose kind no adapter has is
/// left out: that is a problem of the entry, reported for the entry.
fn model_problems(config: &Config, text: &str) -> Vec<Problem> {
    let Err(errors) = registry::direct_models(config) else {
        return Vec::new();
    };
    let models = |side| model_positions(text, side);
    let (stt, tts) = (models(ChainKind::Stt), models(ChainKind::Tts));
    let entries = provider_positions(text);
    let mut problems = Vec::new();
    for error in errors {
        let Some(name) = error.entry() else { continue };
        if error.kind() == RegistryErrorKind::UnknownKind {
            continue;
        }
        let at = match error.model() {
            Some((ChainKind::Stt, place)) => stt.get(name).and_then(|models| models.get(place)),
            Some((ChainKind::Tts, place)) => tts.get(name).and_then(|models| models.get(place)),
            None => entries.get(name),
        };
        problems.push((at.copied(), error.to_string()));
    }
    problems
}

/// The targets a chain cannot use: each target whose provider entry is of a
/// kind that does not serve the kind of the chain, at the place where the
/// target is written. `sides` gives the sides of a provider kind. A target
/// whose provider entry has a kind that `sides` does not know is left out:
/// that is a problem of the entry, reported for the entry.
fn side_problems(
    config: &Config,
    text: &str,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Vec<Problem> {
    let positions = target_positions(text);
    let mut problems = Vec::new();
    for (name, chain) in &config.chains {
        let written = chain.steps.iter().enumerate().flat_map(|(step, config)| {
            let targets = config.targets.iter().enumerate();
            targets.map(move |(place, target)| (step, place, target))
        });
        for (step, place, target) in written {
            let Some(message) = wrong_side(name, chain.kind, target, config, sides) else {
                continue;
            };
            let steps = positions.get(name);
            let at = steps.and_then(|steps| steps.get(step)?.get(place));
            problems.push((at.copied(), message));
        }
    }
    problems
}

/// What is wrong with `target` in the chain named `chain`, of kind `kind`,
/// when the kind of its provider entry does not serve that kind of chain.
fn wrong_side(
    chain: &str,
    kind: ChainKind,
    target: &TargetRef,
    config: &Config,
    sides: &dyn Fn(&str) -> Option<Sides>,
) -> Option<String> {
    let entry = config.providers.get(&target.provider)?;
    let served = sides(&entry.kind)?;
    let message = || {
        format!(
            "chain `{chain}` is of kind `{kind}` and cannot use its target `{target}`: provider \
             `{}` is of kind `{}`, which has no `{kind}` side",
            target.provider, entry.kind
        )
    };
    (!served.serves(kind)).then(message)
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
