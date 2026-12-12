//! Checks of the `[chains.<name>]` tables.

use std::collections::BTreeSet;

use toml::Spanned;

use super::error::Findings;
use super::raw::{RawChain, RawStep};
use super::values::{entry_name, millis, quoted, strategy};
use super::{ChainConfig, ChainKind, ConfigErrorKind, Effective, StepConfig, TargetRef, sections};

/// What the checks of one chain need from the rest of the file.
pub(super) struct Context<'a> {
    /// The names of the provider entries the file has.
    pub providers: &'a BTreeSet<&'a str>,
    /// The gateway's routing sections, which the chain's tables are laid over.
    pub gateway: &'a Effective,
}

/// Checks one chain. `None` when a key the chain cannot do without is absent
/// or wrong; a finding then says so.
pub(super) fn chain(
    name: &Spanned<String>,
    raw: &RawChain,
    context: &Context<'_>,
    out: &mut Findings,
) -> Option<ChainConfig> {
    entry_name(name, "chain", out);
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
        .map(|raw| step(raw, deadline_ms, context, out))
        .collect();
    let gateway = context.gateway;
    Some(ChainConfig {
        retry: sections::retry(&raw.retry, &gateway.retry, out),
        fallback: sections::fallback(&raw.fallback),
        health: sections::health(&raw.health, &gateway.health, out),
        latency: sections::latency(&raw.latency, out),
        kind: kind?,
        deadline_ms: deadline_ms?,
        steps,
    })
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

fn step(
    raw: &Spanned<RawStep>,
    chain_deadline_ms: Option<u64>,
    context: &Context<'_>,
    out: &mut Findings,
) -> StepConfig {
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
    let targets = written
        .map(|targets| targets.get_ref().as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|raw| target(raw, context.providers, out))
        .collect();
    let deadline_ms = millis(raw.deadline_ms.as_ref(), "deadline_ms", out);
    if let (Some(written), Some(step), Some(chain)) =
        (&raw.deadline_ms, deadline_ms, chain_deadline_ms)
        && step > chain
    {
        out.push(
            written.span().start,
            ConfigErrorKind::ExceedsLimit,
            format!(
                "the step's `deadline_ms` is {step} and the chain's is {chain}; a step \
                 deadline must not be above the chain deadline"
            ),
        );
    }
    StepConfig {
        targets,
        strategy: strategy(raw.strategy.as_ref(), out),
        deadline_ms,
    }
}

fn target(
    raw: &Spanned<String>,
    providers: &BTreeSet<&str>,
    out: &mut Findings,
) -> Option<TargetRef> {
    let Some(target) = TargetRef::parse(raw.get_ref()) else {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidTarget,
            "a target is written `provider/model`, with both parts present".to_owned(),
        );
        return None;
    };
    if !providers.contains(target.provider.as_str()) {
        let configured = if providers.is_empty() {
            "the file configures no provider".to_owned()
        } else {
            format!(
                "the configured providers are {}",
                quoted(providers.iter().copied())
            )
        };
        out.push(
            raw.span().start,
            ConfigErrorKind::UnknownProvider,
            format!(
                "no provider named `{}` is configured; {configured}",
                target.provider
            ),
        );
        return None;
    }
    Some(target)
}
