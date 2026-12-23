//! The steps of a chain, built from the chain's table and the built
//! providers.

use std::time::Duration;

use super::{ChainBuildError, Provider, Providers, Step, Written};
use crate::config::{ChainConfig, ChainKind, LatencyConfig, StepConfig, TargetRef};
use crate::routing::select::Selectors;
use crate::routing::target::{TargetId, expand};

/// What building the steps of one chain needs.
pub(super) struct Build<'a> {
    /// The name of the chain, for its errors.
    pub(super) chain: &'a str,
    pub(super) config: &'a ChainConfig,
    pub(super) latency: &'a LatencyConfig,
    pub(super) providers: &'a Providers,
    /// The longest time a step may have.
    pub(super) longest: Duration,
}

impl Build<'_> {
    /// The steps of the chain. `side` takes from a built provider the side
    /// the chain's kind needs.
    pub(super) fn steps<P>(
        &self,
        steps: &[StepConfig],
        side: impl Fn(&Provider) -> Option<P>,
    ) -> Result<Vec<Step<P>>, ChainBuildError> {
        if steps.is_empty() || steps.iter().any(|step| step.targets.is_empty()) {
            return Err(ChainBuildError::NoTargets {
                chain: self.chain.to_owned(),
            });
        }
        steps.iter().map(|step| self.step(step, &side)).collect()
    }

    fn step<P>(
        &self,
        step: &StepConfig,
        side: &impl Fn(&Provider) -> Option<P>,
    ) -> Result<Step<P>, ChainBuildError> {
        let written = step
            .targets
            .iter()
            .map(|target| self.written(target, side))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Step {
            deadline: step.deadline_or(self.config).min(self.longest),
            selectors: Selectors::new(step.strategy, self.latency),
            keys: step
                .targets
                .iter()
                .map(|target| TargetId::of(target, 0))
                .collect(),
            written,
        })
    }

    /// The targets one written target stands for.
    fn written<P>(
        &self,
        target: &TargetRef,
        side: &impl Fn(&Provider) -> Option<P>,
    ) -> Result<Written<P>, ChainBuildError> {
        let entry = self
            .providers
            .entries
            .get(&target.provider)
            .filter(|entry| !entry.credentials.is_empty())
            .ok_or_else(|| ChainBuildError::NoProvider {
                chain: self.chain.to_owned(),
                provider: target.provider.clone(),
            })?;
        let providers = entry
            .credentials
            .iter()
            .enumerate()
            .map(|(credential, built)| {
                side(built).ok_or_else(|| ChainBuildError::WrongKind {
                    chain: self.chain.to_owned(),
                    target: TargetId::of(target, credential),
                    kind: self.config.kind,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let kind = self.config.kind;
        let voices = match kind {
            ChainKind::Stt => Vec::new(),
            ChainKind::Tts => self.providers.voices(&target.provider, &target.model),
        };
        Ok(Written {
            target: target.clone(),
            selectors: Selectors::new(entry.strategy, self.latency),
            ids: expand(target, providers.len()),
            providers,
            limits: self.providers.limits(&target.provider, &target.model, kind),
            voices,
        })
    }
}
