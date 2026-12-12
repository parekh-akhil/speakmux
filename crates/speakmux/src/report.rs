//! The report of `speakmux check-config`: what a valid configuration will
//! do, as plain text.
//!
//! The report is made from the configuration alone. Its order is fixed
//! (entries and chains by name, fields as the sections declare them), its
//! lines end with `\n` on every platform, and it holds no colour, no time
//! and no path, so the same file gives the same text everywhere.

use std::collections::BTreeSet;

use speakmux_core::config::{
    ChainConfig, Config, Effective, FallbackConfig, HealthConfig, LatencyConfig, ProviderEntry,
    RetryConfig, SecretSource, StepConfig, Strategy,
};
use speakmux_core::routing::target::expand;

/// The mark of a value that differs from its default.
const CHANGED: &str = "changed from";

/// The mark of a value that the chain's own table sets.
const ON_CHAIN: &str = "set on this chain";

/// The lines of a report, each indented by its depth.
#[derive(Default)]
struct Lines(Vec<String>);

impl Lines {
    fn add(&mut self, depth: usize, text: &str) {
        self.0.push(format!("{}{text}", "  ".repeat(depth)));
    }

    fn blank(&mut self) {
        self.0.push(String::new());
    }

    /// The text: every line ended by `\n`.
    fn finish(self) -> String {
        self.0.into_iter().map(|line| line + "\n").collect()
    }
}

/// The report on `config`.
///
/// For each provider entry: its kind, base URL, strategy and credentials,
/// each credential by the name of its variable and whether `env` has it set.
/// For each chain: its kind and deadline, its steps with the targets each
/// one expands to, and the effective value of every field of `[retry]`,
/// `[fallback]`, `[health]` and `[latency]`, by the names the file uses. A
/// value that differs from its default, or that the chain's own table sets,
/// is marked.
///
/// No secret is read: `env` is asked only whether a variable is set.
pub fn report(config: &Config, env: &dyn SecretSource) -> String {
    let mut lines = Lines::default();
    lines.add(0, &format!("Providers ({})", config.providers.len()));
    for (name, entry) in &config.providers {
        lines.blank();
        provider(name, entry, env, &mut lines);
    }
    lines.blank();
    lines.add(0, &format!("Chains ({})", config.chains.len()));
    for (name, chain) in &config.chains {
        if let Some(effective) = config.effective(name) {
            lines.blank();
            self::chain(name, chain, &effective, config, &mut lines);
        }
    }
    lines.blank();
    lines.add(0, &variables(config, env));
    lines.finish()
}

fn provider(name: &str, entry: &ProviderEntry, env: &dyn SecretSource, lines: &mut Lines) {
    lines.add(1, name);
    lines.add(2, &format!("kind = \"{}\"", entry.kind));
    if let Some(base_url) = &entry.base_url {
        lines.add(2, &format!("base_url = \"{base_url}\""));
    }
    lines.add(2, &format!("strategy = \"{}\"", entry.strategy));
    lines.add(2, &format!("credentials: {}", entry.credentials.len()));
    for credential in &entry.credentials {
        let set = if credential.is_set(env) {
            "is set"
        } else {
            "is not set"
        };
        lines.add(3, &format!("{credential} {set}"));
    }
}

fn chain(
    name: &str,
    chain: &ChainConfig,
    effective: &Effective,
    config: &Config,
    lines: &mut Lines,
) {
    lines.add(1, name);
    lines.add(2, &format!("kind = \"{}\"", chain.kind));
    lines.add(2, &format!("deadline_ms = {}", chain.deadline_ms));
    for (index, step) in chain.steps.iter().enumerate() {
        self::step(index + 1, step, chain, config, lines);
    }
    let defaults = (RetryConfig::default(), FallbackConfig::default());
    section(
        "[retry]",
        &effective.retry.fields(),
        &defaults.0.fields(),
        &chain.retry.set(),
        lines,
    );
    let fallback = effective.fallback.fields();
    section(
        "[fallback]",
        &fallback,
        &defaults.1.fields(),
        &chain.fallback.set(),
        lines,
    );
    let health = HealthConfig::default().fields();
    section(
        "[health]",
        &effective.health.fields(),
        &health,
        &chain.health.set(),
        lines,
    );
    let title = if uses_latency(chain, config) {
        "[latency]"
    } else {
        "[latency]  (not used: no strategy of this chain is \"latency\")"
    };
    let latency = LatencyConfig::default().fields();
    section(
        title,
        &effective.latency.fields(),
        &latency,
        &chain.latency.set(),
        lines,
    );
}

/// One step: its number counted from 1, its strategy, the time it may take
/// and its targets, each with the targets it stands for.
fn step(number: usize, step: &StepConfig, chain: &ChainConfig, config: &Config, lines: &mut Lines) {
    lines.add(2, &format!("step {number}"));
    lines.add(3, &format!("strategy = \"{}\"", step.strategy));
    // The time of a step and the targets a written target stands for are
    // taken from the rules a built chain uses.
    let deadline = step.deadline_or(chain).as_millis();
    let mark = match step.deadline_ms {
        Some(_) => "",
        None => "  (the chain's)",
    };
    lines.add(3, &format!("deadline_ms = {deadline}{mark}"));
    lines.add(3, &format!("targets: {}", step.targets.len()));
    for written in &step.targets {
        let credentials = config
            .providers
            .get(&written.provider)
            .map_or(0, |entry| entry.credentials.len());
        let names: Vec<String> = expand(written, credentials)
            .iter()
            .map(ToString::to_string)
            .collect();
        let expanded = match names.len() {
            1 => "1 credential".to_owned(),
            count => format!("{count} credentials ({})", names.join(", ")),
        };
        lines.add(4, &format!("{written}: {expanded}"));
    }
}

/// One routing section of a chain: every field with its effective value,
/// marked when it differs from the default or is set by the chain's table.
fn section(
    title: &str,
    effective: &[(&'static str, String)],
    defaults: &[(&'static str, String)],
    on_chain: &[&'static str],
    lines: &mut Lines,
) {
    lines.add(2, title);
    for ((field, value), (_, default)) in effective.iter().zip(defaults) {
        let changed = (value != default).then(|| format!("{CHANGED} {default}"));
        let set = on_chain.contains(field).then(|| ON_CHAIN.to_owned());
        let marks: Vec<String> = changed.into_iter().chain(set).collect();
        if marks.is_empty() {
            lines.add(3, &format!("{field} = {value}"));
        } else {
            lines.add(3, &format!("{field} = {value}  ({})", marks.join(", ")));
        }
    }
}

/// Whether anything of `chain` is ordered by latency: one of its steps, or
/// the credentials of a provider entry one of its targets names.
fn uses_latency(chain: &ChainConfig, config: &Config) -> bool {
    let by_latency = |strategy: Strategy| strategy == Strategy::Latency;
    chain.steps.iter().any(|step| {
        by_latency(step.strategy)
            || step.targets.iter().any(|target| {
                let entry = config.providers.get(&target.provider);
                entry.is_some_and(|entry| by_latency(entry.strategy))
            })
    })
}

/// The last line: which of the variables the file refers to are not set.
fn variables(config: &Config, env: &dyn SecretSource) -> String {
    let all: BTreeSet<&str> = config
        .providers
        .values()
        .flat_map(|entry| entry.credentials.iter().map(|credential| credential.name()))
        .collect();
    let missing: Vec<&str> = all
        .iter()
        .copied()
        .filter(|name| !env.is_set(name))
        .collect();
    if all.is_empty() {
        "Environment variables: none referenced".to_owned()
    } else if missing.is_empty() {
        format!("Environment variables: all {} are set", all.len())
    } else {
        format!(
            "Environment variables not set ({} of {}): {}",
            missing.len(),
            all.len(),
            missing.join(", ")
        )
    }
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
