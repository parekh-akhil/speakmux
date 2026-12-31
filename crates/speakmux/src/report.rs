//! The report of `speakmux check-config`: what a valid configuration will
//! do, as plain text.
//!
//! The report is made from the configuration alone. Its order is fixed
//! (entries and chains by name, fields as the sections declare them), its
//! lines end with `\n` on every platform, and it holds no colour, no time
//! and no path, so the same file gives the same text everywhere.
//!
//! A provider entry, a chain, a step, the effective sections and the
//! gateway's own settings are each taken apart field by field, with no field
//! left out, so a field that is added does not compile here until the report
//! shows it.

use std::collections::{BTreeMap, BTreeSet};

use speakmux_core::config::{
    AdminConfig, AuthConfig, BillingConfig, ChainConfig, ChunkingConfig, Config, Effective,
    FallbackConfig, HealthConfig, LatencyConfig, LocalConfig, MetricsConfig, Origin, ProviderEntry,
    ProxyConfig, RetryConfig, SecretRef, SecretSource, ServerConfig, StepConfig, StoreConfig,
    Strategy, StreamingConfig, TargetRef, TelemetryConfig, UsageConfig, is_shown_model,
};
use speakmux_core::routing::chain::ModelInfo;
use speakmux_core::routing::target::expand;
use speakmux_providers::registry;

use self::section::{Lines, Section, section};

#[path = "report_agents.rs"]
mod agents;

#[path = "report_section.rs"]
mod section;

#[path = "report_provider.rs"]
mod entry;

#[path = "report_proxies.rs"]
mod proxies;

#[path = "report_warning.rs"]
mod warning;

#[path = "report_voices.rs"]
mod voices;

#[path = "report_voice_warning.rs"]
mod voice_warning;

/// What the marks on a value mean. Printed once, above the chains.
const MARKS: [&str; 4] = [
    "no mark              the value is the default",
    "(default N)          the value is not the default, which is N; alone, it is set in the \
     gateway's section",
    "(set on this chain)  the chain's own table sets the value",
    "(gateway N)          the gateway's section says N and the chain sets another value",
];

/// The note on `[latency]` where nothing is ordered by latency.
const NO_LATENCY: &str = "not used: no strategy of this chain is \"latency\"";

/// The report on `config`.
///
/// For each provider entry: its kind, base URL, strategy, credentials and
/// the lists `stt_models` and `tts_models` it writes, each credential by
/// the name of its variable and whether `env` has it set, and the models a
/// request may name directly, `entry/model`, with the sides each serves
/// ([`registry::direct_models`]). For each chain: its kind and deadline,
/// its steps with the keys each target is tried with, and the effective
/// value of every field of `[retry]`, `[fallback]`, `[health]` and
/// `[latency]`, by the names the file uses, and what the chain sets of
/// `default_voice`, `default_language` (text to speech only) and `languages`.
/// For each voice agent, when there is one: who listens, answers and speaks.
/// Then every field of `[server]`, `[server.auth]`, `[chunking]` and
/// `[streaming]`, each
/// gateway key by the name of its variable and whether `env` has it set, and
/// `[voices]` with its aliases and `[language]` with its scripts. A mark on
/// a value says where it comes from: the default, the gateway's section or
/// the chain's own table.
///
/// A warning follows for each target whose model the manifest of its
/// provider's kind does not list ([`registry::lists`]), for what a proxy
/// lets others read, and for the likely mistakes of voices and languages.
///
/// The report ends with the variables that are not set and, when
/// `refusing` is more than 0, a line that says that `serve` will refuse to
/// start while the variables of `refusing` gateway keys and credentials are
/// not set: the count of
/// [`Config::serving_problems`](speakmux_core::config::Config::serving_problems)
/// of that kind.
///
/// No secret is resolved or printed: `env` is asked only whether a variable
/// is set.
pub fn report(config: &Config, env: &dyn SecretSource, refusing: usize) -> String {
    let direct = registry::direct_models(config).unwrap_or_default();
    let mut lines = Lines::default();
    lines.add(0, &format!("Providers ({})", config.providers.len()));
    for (name, entry) in &config.providers {
        lines.blank();
        entry::provider(name, entry, env, direct.get(name), &mut lines);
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
    agents::agents(config, env, &mut lines);
    if let Some(note) = nothing_to_route(config, &direct) {
        lines.blank();
        lines.add(0, note);
    }
    lines.blank();
    gateway(config, env, &mut lines);
    lines.blank();
    let mut warnings = warning::unlisted_models(config);
    warnings.extend(warning::proxies(config));
    warnings.extend(warning::metrics(config));
    warnings.extend(warning::telemetry(config));
    warnings.extend(warning::pass_through(config));
    warnings.extend(voice_warning::voices_and_languages(config));
    for warning in &warnings {
        lines.add(0, warning);
    }
    if !warnings.is_empty() {
        lines.blank();
    }
    lines.add(0, &variables(config, env));
    if refusing > 0 {
        lines.add(0, &refused_start(refusing));
    }
    lines.finish()
}

/// The note of a file that defines no chain: such a file is valid, and
/// serves at most the models its provider entries serve directly.
fn nothing_to_route(
    config: &Config,
    direct: &BTreeMap<String, Vec<ModelInfo>>,
) -> Option<&'static str> {
    if !config.chains.is_empty() {
        return None;
    }
    if config.providers.is_empty() {
        return Some(
            "Note: the file defines no provider and no chain, so no request can be routed.",
        );
    }
    let served = direct.values().any(|models| !models.is_empty());
    Some(if served {
        "Note: the file defines no chain, so a request can name only a direct model, \
         `provider/model`."
    } else {
        "Note: the file defines no chain, so no request can be routed."
    })
}

/// A reference and whether `env` has its variable set: `env:NAME is set`.
fn is_set(reference: &SecretRef, env: &dyn SecretSource) -> String {
    let set = if reference.is_set(env) {
        "is set"
    } else {
        "is not set"
    };
    format!("{reference} {set}")
}

/// The note of a file with authentication on and no gateway key.
const NO_GATEWAY_KEY: &str = "no key is listed: an app is served only with an access key made on \
                              the web page (Access keys)";

/// The gateway's own settings: `[server]`, `[server.auth]` with each key
/// and whether its variable is set, `[chunking]`, `[streaming]`, `[admin]`, `[store]`,
/// `[usage]`, `[local]`, `[billing]`, `[prices]`, `[proxies]`, `[network]`
/// `[metrics]` and `[telemetry]`.
fn gateway(config: &Config, env: &dyn SecretSource, lines: &mut Lines) {
    let ServerConfig {
        listen: _,
        max_request_bytes: _,
        default_speech_format: _,
        direct_deadline_ms: _,
        header_read_timeout_ms: _,
        body_read_timeout_ms: _,
        write_timeout_ms: _,
        shutdown_grace_ms: _,
        max_connections: _,
        log_provider_messages: _,
        auth,
    } = &config.server;
    let AuthConfig { enabled, keys } = auth;
    lines.add(0, "Gateway settings");
    lines.blank();
    gateway_section("[server]", &config.server, ServerConfig::fields).print(1, lines);
    gateway_section("[server.auth]", auth, AuthConfig::fields).print(1, lines);
    for key in keys {
        lines.add(3, &is_set(key, env));
    }
    if *enabled && keys.is_empty() {
        lines.add(3, NO_GATEWAY_KEY);
    }
    gateway_section("[chunking]", &config.chunking, ChunkingConfig::fields).print(1, lines);
    gateway_section("[streaming]", &config.streaming, StreamingConfig::fields).print(1, lines);
    gateway_section("[admin]", &config.admin, AdminConfig::fields).print(1, lines);
    gateway_section("[store]", &config.store, StoreConfig::fields).print(1, lines);
    gateway_section("[usage]", &config.usage, UsageConfig::fields).print(1, lines);
    gateway_section("[local]", &config.local, LocalConfig::fields).print(1, lines);
    gateway_section("[billing]", &config.billing, BillingConfig::fields).print(1, lines);
    prices(config, lines);
    proxies::proxies(config, env, lines);
    gateway_section("[metrics]", &config.metrics, MetricsConfig::fields).print(1, lines);
    for (_, secret) in config.metrics.secrets() {
        lines.add(3, &is_set(secret, env));
    }
    gateway_section("[telemetry]", &config.telemetry, TelemetryConfig::fields).print(1, lines);
    voices::voices(config, lines);
    voices::language(config, lines);
}

/// `[prices]`: how many prices the file sets, and each price under its
/// target. A model that may be a secret is not shown.
fn prices(config: &Config, lines: &mut Lines) {
    let count = config.prices.iter().count();
    lines.add(1, &format!("[prices] ({count})"));
    for (entry, model, price) in config.prices.iter() {
        let model = if is_shown_model(model) {
            model
        } else {
            HIDDEN_PRICED_MODEL
        };
        let mut parts = vec![format!("unit = \"{}\"", unit_name(price.unit))];
        match &price.tokens {
            Some(rates) => parts.extend(
                rates
                    .listed()
                    .into_iter()
                    .map(|(name, rate)| format!("tokens.{name} = {rate}")),
            ),
            None => parts.push(format!("amount = {}", price.amount)),
        }
        if let Some(seconds) = price.min_billed_seconds {
            parts.push(format!("min_billed_seconds = {seconds}"));
        }
        if let Some(addon) = price.prompt_addon {
            parts.push(format!("prompt_addon = {addon}"));
        }
        parts.push(format!("as_of = \"{}\"", price.as_of));
        lines.add(2, &format!("\"{entry}/{model}\": {}", parts.join(", ")));
    }
}

/// What `[prices]` shows for a model that may be a secret.
const HIDDEN_PRICED_MODEL: &str = "(model not shown)";

/// The name the file writes `unit` by.
fn unit_name(unit: speakmux_core::manifest::PriceUnit) -> &'static str {
    use speakmux_core::manifest::PriceUnit;
    match unit {
        PriceUnit::UsdPerAudioHour => "usd_per_audio_hour",
        PriceUnit::UsdPerMillionChars => "usd_per_million_chars",
        PriceUnit::InrPerAudioHour => "inr_per_audio_hour",
        PriceUnit::InrPerMillionChars => "inr_per_million_chars",
        PriceUnit::UsdPerMillionTokens => "usd_per_million_tokens",
    }
}

/// A section of the gateway's own settings. It has no chain table, so its
/// only mark is the default.
fn gateway_section<C: Default>(
    title: &'static str,
    value: &C,
    fields: fn(&C) -> Vec<(&'static str, String)>,
) -> Section {
    section(title, [value, value], fields)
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
        display_name,
        deadline_ms,
        steps,
        retry: _,
        fallback: _,
        health: _,
        latency: _,
        default_voice,
        default_language,
        languages,
    } = chain;
    lines.add(1, name);
    lines.add(2, &format!("kind = \"{kind}\""));
    if let Some(display_name) = display_name {
        lines.add(2, &format!("display_name = {display_name:?}"));
    }
    lines.add(2, &format!("deadline_ms = {deadline_ms}"));
    let (voice, language) = (default_voice.as_deref(), default_language.as_deref());
    let aliases = &config.voices.aliases;
    voices::chain_settings(voice, language, languages, aliases, lines);
    for (index, step) in steps.iter().enumerate() {
        self::step(index + 1, step, chain, config, lines);
    }
    for section in &sections(chain, effective, config) {
        section.print(2, lines);
    }
}

/// The four routing sections of `chain`, with the values `effective` that
/// the chain runs with.
fn sections(chain: &ChainConfig, effective: &Effective, config: &Config) -> [Section; 4] {
    let ChainConfig {
        kind: _,
        display_name: _,
        deadline_ms: _,
        steps: _,
        retry,
        fallback,
        health,
        latency,
        default_voice: _,
        default_language: _,
        languages: _,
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
        section(
            "[latency]",
            [latency_in_effect, &config.latency],
            LatencyConfig::fields,
        )
        .on(latency.set())
        .noted(unused),
    ]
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
        let TargetRef { provider, model } = written;
        let target = format!("{provider}/{}", entry::shown(model));
        lines.add(4, &format!("{target}: {}", keys(written, config)));
    }
}

/// The keys the written target is tried with: how many, and the variable of
/// each in the order of the provider entry's list. The second variable is
/// the key that a trace or an error message names with `#2`. Which keys a
/// written target stands for is taken from the rule a built chain uses.
fn keys(written: &TargetRef, config: &Config) -> String {
    let entry = config.providers.get(&written.provider);
    if entry.is_some_and(ProviderEntry::is_local) {
        return "on this computer, no key".to_owned();
    }
    let credentials = entry.map_or(&[][..], |entry| entry.credentials.as_slice());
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

/// The line on the start of `serve` while the variables of `refusing`
/// gateway keys and credentials are not set.
fn refused_start(refusing: usize) -> String {
    let which = if refusing == 1 {
        "the variable of 1 gateway key or credential is".to_owned()
    } else {
        format!("the variables of {refusing} gateway keys and credentials are")
    };
    format!("`serve` will refuse to start while {which} not set.")
}

/// The line on the variables: which of the variables the file refers to, for a
/// credential, a gateway key or a proxy, are not set. When the file refers to keys of
/// the secrets file, a second line says which of them it does not have.
fn variables(config: &Config, env: &dyn SecretSource) -> String {
    let credentials = config
        .providers
        .values()
        .flat_map(|entry| entry.credentials.iter());
    let references: BTreeSet<&SecretRef> = credentials
        .chain(&config.server.auth.keys)
        .chain(config.proxies.values().flat_map(ProxyConfig::secrets))
        .collect();
    let names = |origin: Origin| -> BTreeSet<&SecretRef> {
        references
            .iter()
            .copied()
            .filter(|reference| reference.origin() == origin)
            .collect()
    };
    let all = names(Origin::Env);
    let missing: Vec<&str> = all
        .iter()
        .filter(|reference| !reference.is_set(env))
        .map(|reference| reference.name())
        .collect();
    let line = if all.is_empty() {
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
    };
    let secrets = names(Origin::SecretsFile);
    if secrets.is_empty() {
        return line;
    }
    let missing: Vec<&str> = secrets
        .iter()
        .filter(|reference| !reference.is_set(env))
        .map(|reference| reference.name())
        .collect();
    let second = if missing.is_empty() {
        format!("Keys of the secrets file: all {} are there", secrets.len())
    } else {
        format!(
            "Keys missing from the secrets file ({} of {}): {}",
            missing.len(),
            secrets.len(),
            missing.join(", ")
        )
    };
    format!("{line}\n{second}")
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "report_gateway_tests.rs"]
mod gateway_tests;

#[cfg(test)]
#[path = "report_voices_tests.rs"]
mod voices_tests;

#[cfg(test)]
#[path = "report_voice_warning_tests.rs"]
mod voice_warning_tests;
