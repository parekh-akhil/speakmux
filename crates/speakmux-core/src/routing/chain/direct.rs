//! Direct chains: what serves a request that names `provider/model` instead
//! of a chain.

use std::collections::BTreeMap;

use super::{Chain, ChainBuildError, Providers};
use crate::config::{ChainConfig, ChainKind, Config, Effective, StepConfig, Strategy, TargetRef};
use crate::manifest::{Kind, Model};
use crate::routing::limits::Limits;

/// One model a provider entry may serve directly: its id as the provider
/// names it, the side it serves and its limits.
///
/// The provider registry says which models an entry may serve; a model that
/// serves both sides is two of these, one per side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfo {
    /// The model, as the provider names it and a target writes it after the
    /// `/`.
    pub id: String,
    /// The side the model serves.
    pub kind: ChainKind,
    /// What the model accepts.
    pub limits: Limits,
}

impl From<&Model> for ModelInfo {
    fn from(model: &Model) -> Self {
        Self {
            id: model.id.clone(),
            kind: match model.kind {
                Kind::Stt => ChainKind::Stt,
                Kind::Tts => ChainKind::Tts,
            },
            limits: Limits::from(model),
        }
    }
}

/// The direct chains of one `provider/model`: one for each side the model
/// serves, `None` for a side it does not.
#[derive(Debug, Default)]
pub struct Direct {
    /// The speech-to-text chain.
    pub stt: Option<Chain>,
    /// The text-to-speech chain.
    pub tts: Option<Chain>,
}

impl Direct {
    /// The chain of the side `kind`, when the model serves it.
    #[must_use]
    pub fn get(&self, kind: ChainKind) -> Option<&Chain> {
        match kind {
            ChainKind::Stt => self.stt.as_ref(),
            ChainKind::Tts => self.tts.as_ref(),
        }
    }

    fn slot(&mut self, kind: ChainKind) -> &mut Option<Chain> {
        match kind {
            ChainKind::Stt => &mut self.stt,
            ChainKind::Tts => &mut self.tts,
        }
    }
}

/// Builds a direct chain for every model in `models`, which holds, by the
/// name of each provider entry, the models the entry may serve.
///
/// The chains are keyed by `entry/model`, and each is named so. A chain of
/// the configuration has a name without a `/`, so a direct chain never has
/// the name of one. Each direct chain has one step with one written target,
/// `entry/model`, which stands for one target per key of the entry, ordered
/// by the entry's strategy; its deadline is `direct_deadline_ms` of
/// `[server]`, and its routing sections and its `[chunking]` and `[language]`
/// settings are the gateway's. Its target has the limits of its
/// [`ModelInfo`], whatever `providers` knows of the same model and side, and
/// the voices `providers` knows for the model ([`Providers::load_voices`]).
///
/// A direct chain keeps the health and the latencies of its targets for
/// itself, as any chain does: a key that a configured chain has set aside is
/// still tried by the direct chain of the same target, until it fails there
/// too. The set of direct chains is fixed when they are built; a request
/// that names any other `provider/model` has no chain.
///
/// # Errors
///
/// Returns the error of every chain that cannot be built, and no chain at
/// all: [`ChainBuildError::NoProvider`] when `providers` holds no provider
/// for an entry, and [`ChainBuildError::WrongKind`] when the providers of an
/// entry lack the side of one of its models.
pub fn build_direct(
    config: &Config,
    providers: &Providers,
    models: &BTreeMap<String, Vec<ModelInfo>>,
) -> Result<BTreeMap<String, Direct>, Vec<ChainBuildError>> {
    let effective = Effective {
        retry: config.retry,
        fallback: config.fallback,
        health: config.health,
        latency: config.latency,
    };
    let known = knowing(providers, models);
    let mut chains: BTreeMap<String, Direct> = BTreeMap::new();
    let mut errors = Vec::new();
    for (entry, listed) in models {
        for model in listed {
            let target = TargetRef {
                provider: entry.clone(),
                model: model.id.clone(),
            };
            let name = target.to_string();
            let table = table(model.kind, config.server.direct_deadline_ms, target);
            match Chain::new(
                &name,
                &table,
                &effective,
                &known,
                config.chunking,
                config.language.clone(),
            ) {
                Ok(chain) => {
                    *chains.entry(name).or_default().slot(model.kind) = Some(chain);
                }
                Err(error) => errors.push(error),
            }
        }
    }
    if errors.is_empty() {
        Ok(chains)
    } else {
        Err(errors)
    }
}

/// `providers` with the limits of every model of `models` known.
fn knowing(providers: &Providers, models: &BTreeMap<String, Vec<ModelInfo>>) -> Providers {
    models
        .iter()
        .fold(providers.clone(), |known, (entry, listed)| {
            listed
                .iter()
                .fold(known, |known, model| known.with_model(entry, model.clone()))
        })
}

/// The table of a direct chain: one step over `target`.
fn table(kind: ChainKind, deadline_ms: u64, target: TargetRef) -> ChainConfig {
    ChainConfig {
        kind,
        deadline_ms,
        steps: vec![StepConfig {
            targets: vec![target],
            strategy: Strategy::Ordered,
            deadline_ms: None,
        }],
        retry: Default::default(),
        fallback: Default::default(),
        health: Default::default(),
        latency: Default::default(),
        default_voice: None,
        default_language: None,
        languages: Default::default(),
    }
}
