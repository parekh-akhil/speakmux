//! Checks of the `[chains.<name>]` tables.

use std::collections::{BTreeMap, BTreeSet};

use toml::Spanned;

use super::chain_languages::{self, Facts};
use super::error::Findings;
use super::names::{
    MAX_MODEL_LENGTH, display_name, entry_name, is_entry_name, is_shown_name, quoted, shown,
};
use super::raw::{RawChain, RawStep};
use super::values::{DOUBLE_SHARE, millis, no_duplicates, strategy};
use super::{ChainConfig, ChainKind, ConfigErrorKind, Effective, StepConfig, TargetRef, sections};

/// What the checks of one chain need from the rest of the file.
pub(super) struct Context<'a> {
    /// The names of the provider entries the file has.
    pub providers: &'a BTreeSet<&'a str>,
    /// The gateway's routing sections, which the chain's tables are laid over.
    pub gateway: &'a Effective,
    /// What the chains of the file say of themselves, for a chain that names
    /// another.
    pub chains: &'a BTreeMap<&'a str, Facts>,
}

/// Checks one chain. `None` when a key the chain cannot do without is absent
/// or wrong; a finding then says so.
pub(super) fn chain(
    name: &Spanned<String>,
    raw: &RawChain,
    context: &Context<'_>,
    out: &mut Findings,
) -> Option<ChainConfig> {
    entry_name(name, "a chain name", out);
    let kind = kind(name, raw, out);
    let deadline_ms = match &raw.deadline_ms {
        Some(written) => millis(Some(written), "deadline_ms", out),
        None => {
            missing(name, "deadline_ms", out);
            None
        }
    };
    if raw.steps.is_empty() {
        out.push(
            name.span().start,
            ConfigErrorKind::NoSteps,
            "a chain needs at least one `[[chains.<name>.steps]]` table".to_owned(),
        );
    }
    let steps = raw
        .steps
        .iter()
        .map(|raw| step(raw, context, out))
        .collect();
    let gateway = context.gateway;
    let retry = sections::retry(&raw.retry, &gateway.retry, out);
    let health = sections::health(&raw.health, &gateway.health, out);
    let latency = sections::latency(&raw.latency, out);
    let defaults = chain_languages::defaults(raw, kind, out);
    let languages = chain_languages::languages(name.get_ref(), kind, raw, context.chains, out);
    // The kind plays no part in the deadlines, so the steps' deadlines are
    // checked even when it is absent or wrong; any kind will do for that.
    let chain = ChainConfig {
        kind: kind.unwrap_or(ChainKind::Stt),
        display_name: display_name(raw.display_name.as_ref(), out),
        deadline_ms: deadline_ms?,
        steps,
        retry,
        fallback: sections::fallback(&raw.fallback),
        health,
        latency,
        default_voice: defaults.voice,
        default_language: defaults.language,
        languages,
    };
    step_deadlines(raw, &chain, out);
    kind.map(|kind| ChainConfig { kind, ..chain })
}

/// Records a finding for each step that wrote a deadline above the chain's.
fn step_deadlines(raw: &RawChain, chain: &ChainConfig, out: &mut Findings) {
    for (raw, step) in raw.steps.iter().zip(&chain.steps) {
        if let Some(written) = &raw.get_ref().deadline_ms
            && let Some(own) = step.deadline()
            && own > chain.deadline()
        {
            out.push(
                written.span().start,
                ConfigErrorKind::ExceedsLimit,
                format!(
                    "the step's `deadline_ms` is {} and the chain's is {}; a step deadline \
                     must not be above the chain deadline",
                    own.as_millis(),
                    chain.deadline_ms
                ),
            );
        }
    }
}

fn kind(name: &Spanned<String>, raw: &RawChain, out: &mut Findings) -> Option<ChainKind> {
    let Some(written) = &raw.kind else {
        missing(name, "kind", out);
        return None;
    };
    let found = ChainKind::ALL
        .into_iter()
        .find(|kind| kind.name() == written.get_ref());
    if found.is_none() {
        out.push(
            written.span().start,
            ConfigErrorKind::UnknownChainKind,
            format!(
                "`kind` of a chain must be one of {}",
                quoted(ChainKind::ALL.map(ChainKind::name))
            ),
        );
    }
    found
}

fn missing(name: &Spanned<String>, key: &str, out: &mut Findings) {
    out.push(
        name.span().start,
        ConfigErrorKind::MissingKey,
        format!("a chain needs `{key}`"),
    );
}

fn step(raw: &Spanned<RawStep>, context: &Context<'_>, out: &mut Findings) -> StepConfig {
    let at = raw.span().start;
    let raw = raw.get_ref();
    let written = raw.targets.as_ref();
    if written.is_none_or(|targets| targets.get_ref().is_empty()) {
        out.push(
            written.map_or(at, |targets| targets.span().start),
            ConfigErrorKind::NoTargets,
            "a step needs `targets` with at least one `provider/model`".to_owned(),
        );
    }
    let found: Vec<(usize, TargetRef)> = written
        .map(|targets| targets.get_ref().as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|raw| Some((raw.span().start, target(raw, context.providers, out)?)))
        .collect();
    no_duplicates(&found, "`targets`", DOUBLE_SHARE, out);
    StepConfig {
        targets: found.into_iter().map(|(_, target)| target).collect(),
        strategy: strategy(raw.strategy.as_ref(), out),
        deadline_ms: millis(raw.deadline_ms.as_ref(), "deadline_ms", out),
    }
}

/// A target. No finding repeats what is written unless it is an ordinary,
/// short name, because anything else may be a secret.
pub(super) fn target(
    raw: &Spanned<String>,
    providers: &BTreeSet<&str>,
    out: &mut Findings,
) -> Option<TargetRef> {
    let Some(target) = TargetRef::parse(raw.get_ref()) else {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidTarget,
            format!(
                "a target is written `provider/model`: the name of a provider, a `/`, and a \
                 model of 1 to {MAX_MODEL_LENGTH} characters without whitespace, control \
                 characters, invisible format characters or an empty part between two `/`; \
                 what is written here is not shown"
            ),
        );
        return None;
    };
    let part = "the provider part of this target";
    known_provider(raw.span().start, &target.provider, part, providers, out).then_some(target)
}

/// Whether `name`, written at byte `at`, names a provider entry of the file;
/// if not, a finding says so. `what` says what the name is, for the finding
/// that does not show it.
pub(super) fn known_provider(
    at: usize,
    name: &str,
    what: &str,
    providers: &BTreeSet<&str>,
    out: &mut Findings,
) -> bool {
    let known = providers.contains(name);
    if !known {
        out.push(
            at,
            ConfigErrorKind::UnknownProvider,
            unknown_provider(name, what, providers),
        );
    }
    known
}

/// The message for a name that names no provider entry. `what` says what the
/// name is, such as `the provider part of this target`.
fn unknown_provider(name: &str, what: &str, providers: &BTreeSet<&str>) -> String {
    let named = shown(name).map_or_else(
        || {
            format!(
                "{what}, which is not shown because it may be a secret, names no configured \
                 provider"
            )
        },
        |name| format!("no provider named {name} is configured"),
    );
    // A provider name that breaks the rule for names has a finding of its
    // own and is left out here, for the same reason. A valid name that is
    // too long to show is counted.
    let listed: Vec<&str> = providers
        .iter()
        .copied()
        .filter(|name| is_shown_name(name))
        .collect();
    let too_long = providers
        .iter()
        .filter(|name| is_entry_name(name) && !is_shown_name(name))
        .count();
    match (listed.is_empty(), too_long) {
        (true, 0) => format!("{named}; the file configures no provider a target can name"),
        (true, _) => format!("{named}; the names of the configured providers are too long to show"),
        (false, 0) => format!("{named}; the configured providers are {}", quoted(listed)),
        (false, _) => format!(
            "{named}; the configured providers are {} and {too_long} more whose names are too \
             long to show",
            quoted(listed)
        ),
    }
}
