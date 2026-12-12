//! The report of `speakmux check-config`: what a valid configuration will
//! do, as plain text.
//!
//! The report is made from the configuration alone. Its order is fixed
//! (entries and chains by name, fields as the sections declare them), its
//! lines end with `\n` on every platform, and it holds no colour, no time
//! and no path, so the same file gives the same text everywhere.
//!
//! A provider entry, a chain, a step and the effective sections are each
//! taken apart field by field, with no field left out, so a field that is
//! added does not compile here until the report shows it.

use std::collections::BTreeSet;

use speakmux_core::config::{
    ChainConfig, Config, Effective, FallbackConfig, HealthConfig, LatencyConfig, ProviderEntry,
    RetryConfig, SecretSource, StepConfig, Strategy, TargetRef,
};
use speakmux_core::routing::target::expand;

/// What the marks on a value mean. Printed once, above the chains.
const MARKS: [&str; 4] = [
    "no mark              the value is the default",
    "(default N)          the value is not the default, which is N; alone, it is set in the \
     gateway's section",
    "(set on this chain)  the chain's own table sets the value",
    "(gateway N)          the gateway's section says N and the chain sets another value",
];

/// The mark of a value that the chain's own table sets.
const ON_CHAIN: &str = "set on this chain";

/// The note on a section whose `enabled` is `false`.
const DISABLED: &str = "disabled: its other fields are not used";

/// The note on `[latency]` where nothing is ordered by latency.
const NO_LATENCY: &str = "not used: no strategy of this chain is \"latency\"";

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
/// For each chain: its kind and deadline, its steps with the keys each
/// target is tried with, and the effective value of every field of
/// `[retry]`, `[fallback]`, `[health]` and `[latency]`, by the names the
/// file uses. A mark on a value says where it comes from: the default, the
/// gateway's section or the chain's own table.
///
/// No secret is resolved or printed: `env` is asked only whether a variable
/// is set.
pub fn report(config: &Config, env: &dyn SecretSource) -> String {
    let mut lines = Lines::default();
    lines.add(0, &format!("Providers ({})", config.providers.len()));
    for (name, entry) in &config.providers {
        lines.blank();
        provider(name, entry, env, &mut lines);
    }
    lines.blank();
    lines.add(0, &format!("Chains ({})", config.chains.len()));
    if !config.chains.is_empty() {
        lines.blank();
        lines.add(1, "Marks on a value:");
        for mark in MARKS {
            lines.add(2, mark);
        }
    }
    for (name, chain) in &config.chains {
        if let Some(effective) = config.effective(name) {
            lines.blank();
            self::chain(name, chain, &effective, config, &mut lines);
        }
    }
    if let Some(note) = nothing_to_route(config) {
        lines.blank();
        lines.add(0, note);
    }
    lines.blank();
    lines.add(0, &variables(config, env));
    lines.finish()
}

/// The note of a file that defines no chain: such a file is valid and does
/// nothing.
fn nothing_to_route(config: &Config) -> Option<&'static str> {
    match (config.providers.is_empty(), config.chains.is_empty()) {
        (_, false) => None,
        (true, true) => {
            Some("Note: the file defines no provider and no chain, so no request can be routed.")
        }
        (false, true) => Some("Note: the file defines no chain, so no request can be routed."),
    }
}

fn provider(name: &str, entry: &ProviderEntry, env: &dyn SecretSource, lines: &mut Lines) {
    let ProviderEntry {
        kind,
        base_url,
        credentials,
        strategy,
    } = entry;
    lines.add(1, name);
    lines.add(2, &format!("kind = \"{kind}\""));
    if let Some(base_url) = base_url {
        lines.add(2, &format!("base_url = \"{base_url}\""));
    }
    lines.add(2, &format!("strategy = \"{strategy}\""));
    lines.add(2, &format!("credentials ({}):", credentials.len()));
    for credential in credentials {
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
    let ChainConfig {
        kind,
        deadline_ms,
        steps,
        retry: _,
        fallback: _,
        health: _,
        latency: _,
    } = chain;
    lines.add(1, name);
    lines.add(2, &format!("kind = \"{kind}\""));
    lines.add(2, &format!("deadline_ms = {deadline_ms}"));
    for (index, step) in steps.iter().enumerate() {
        self::step(index + 1, step, chain, config, lines);
    }
    for section in &sections(chain, effective, config) {
        section.print(lines);
    }
}

/// The four routing sections of `chain`, with the values `effective` that
/// the chain runs with.
fn sections(chain: &ChainConfig, effective: &Effective, config: &Config) -> [Section; 4] {
    let ChainConfig {
        kind: _,
        deadline_ms: _,
        steps: _,
        retry,
        fallback,
        health,
        latency,
    } = chain;
    let Effective {
        retry: retry_in_effect,
        fallback: fallback_in_effect,
        health: health_in_effect,
        latency: latency_in_effect,
    } = effective;
    let unused = (!uses_latency(chain, config)).then_some(NO_LATENCY);
    [
        section(
            "[retry]",
            [retry_in_effect, &config.retry],
            RetryConfig::fields,
        )
        .on(retry.set()),
        section(
            "[fallback]",
            [fallback_in_effect, &config.fallback],
            FallbackConfig::fields,
        )
        .on(fallback.set()),
        section(
            "[health]",
            [health_in_effect, &config.health],
            HealthConfig::fields,
        )
        .on(health.set()),
        Section {
            note: unused,
            ..section(
                "[latency]",
                [latency_in_effect, &config.latency],
                LatencyConfig::fields,
            )
            .on(latency.set())
        },
    ]
}

/// The section `title` of one chain, with no field set by the chain's own
/// table: `values` holds the section the chain runs with and the gateway's,
/// and `fields` lists the fields of either. The defaults are those of the
/// section's type.
fn section<C: Default>(
    title: &'static str,
    values: [&C; 2],
    fields: fn(&C) -> Vec<(&'static str, String)>,
) -> Section {
    let [effective, gateway] = values;
    Section {
        title,
        effective: fields(effective),
        default: fields(&C::default()),
        gateway: fields(gateway),
        on_chain: Vec::new(),
        note: None,
    }
}

/// One step: its number counted from 1, its strategy, the time it may take
/// and its targets, each with the keys it is tried with.
fn step(number: usize, step: &StepConfig, chain: &ChainConfig, config: &Config, lines: &mut Lines) {
    let StepConfig {
        targets,
        strategy,
        deadline_ms,
    } = step;
    lines.add(2, &format!("step {number}"));
    lines.add(3, &format!("strategy = \"{strategy}\""));
    // The time of a step is taken from the rule a built chain uses.
    let deadline = step.deadline_or(chain).as_millis();
    let mark = match deadline_ms {
        Some(_) => "",
        None => "  (the chain's deadline; the step sets none)",
    };
    lines.add(3, &format!("deadline_ms = {deadline}{mark}"));
    lines.add(3, &format!("targets ({}):", targets.len()));
    for written in targets {
        lines.add(4, &format!("{written}: {}", keys(written, config)));
    }
}

/// The keys the written target is tried with: how many, and the variable of
/// each in the order of the provider entry's list. The second variable is
/// the key that a trace or an error message names with `#2`. Which keys a
/// written target stands for is taken from the rule a built chain uses.
fn keys(written: &TargetRef, config: &Config) -> String {
    let credentials = config
        .providers
        .get(&written.provider)
        .map_or(&[][..], |entry| entry.credentials.as_slice());
    let names: Vec<String> = expand(written, credentials.len())
        .iter()
        .filter_map(|target| credentials.get(target.credential))
        .map(ToString::to_string)
        .collect();
    let count = match names.len() {
        1 => "1 key".to_owned(),
        count => format!("{count} keys"),
    };
    format!("{count} ({})", names.join(", "))
}

/// One routing section of a chain. Each list holds every field of the
/// section in the same order, by the name the file uses.
struct Section {
    title: &'static str,
    /// The values the chain runs with.
    effective: Vec<(&'static str, String)>,
    /// The defaults.
    default: Vec<(&'static str, String)>,
    /// The values of the gateway's section.
    gateway: Vec<(&'static str, String)>,
    /// The fields the chain's own table sets.
    on_chain: Vec<&'static str>,
    /// Why the section is not used, when it is not.
    note: Option<&'static str>,
}

impl Section {
    /// This section with `on_chain` as the fields the chain's own table
    /// sets.
    fn on(self, on_chain: Vec<&'static str>) -> Self {
        Self { on_chain, ..self }
    }

    /// Prints the title, with a note when the section is disabled or not
    /// used, and every field with its effective value and its marks.
    fn print(&self, lines: &mut Lines) {
        let disabled = self
            .effective
            .iter()
            .any(|(field, value)| *field == "enabled" && value == "false");
        let note = if disabled { Some(DISABLED) } else { self.note };
        match note {
            Some(note) => lines.add(2, &format!("{}  ({note})", self.title)),
            None => lines.add(2, self.title),
        }
        let fields = self.effective.iter().zip(&self.default).zip(&self.gateway);
        for (((field, value), (_, default)), (_, gateway)) in fields {
            let marks = marks(value, default, gateway, self.on_chain.contains(field));
            if marks.is_empty() {
                lines.add(3, &format!("{field} = {value}"));
            } else {
                lines.add(3, &format!("{field} = {value}  ({})", marks.join("; ")));
            }
        }
    }
}

/// The marks of a field whose effective value is `value`: the default when
/// the value differs from it; and for a field the chain's own table sets,
/// the gateway's value when it is neither the default nor the value, and
/// that the chain sets it. A value without a mark is the default; one
/// marked with the default alone comes from the gateway's section.
fn marks(value: &str, default: &str, gateway: &str, on_chain: bool) -> Vec<String> {
    let mut marks = Vec::new();
    if value != default {
        marks.push(format!("default {default}"));
    }
    if on_chain {
        if gateway != value && gateway != default {
            marks.push(format!("gateway {gateway}"));
        }
        marks.push(ON_CHAIN.to_owned());
    }
    marks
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
