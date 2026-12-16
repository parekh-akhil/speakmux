//! The warnings in the report of `speakmux check-config`: what is valid and
//! may still be a mistake.

use std::collections::BTreeSet;

use speakmux_core::config::{ChainKind, Config, TargetRef};
use speakmux_providers::registry;

use super::entry::shown;

/// One warning for each target of each chain of `config` whose model the
/// manifest of its provider's kind does not list for the side of the chain
/// ([`registry::lists`]), once for a chain however many steps name it. A
/// model that may be a secret is not shown.
pub(super) fn unlisted_models(config: &Config) -> Vec<String> {
    let mut warnings = Vec::new();
    for (name, chain) in &config.chains {
        let mut seen = BTreeSet::new();
        for target in chain.steps.iter().flat_map(|step| &step.targets) {
            let first = seen.insert((&target.provider, &target.model));
            let warning = unlisted(name, chain.kind, target, config);
            warnings.extend(warning.filter(|_| first));
        }
    }
    warnings
}

fn unlisted(chain: &str, side: ChainKind, target: &TargetRef, config: &Config) -> Option<String> {
    let TargetRef { provider, model } = target;
    let kind = &config.providers.get(provider)?.kind;
    if registry::lists(kind, side, model)? {
        return None;
    }
    let words = match side {
        ChainKind::Stt => "speech to text",
        ChainKind::Tts => "text to speech",
    };
    Some(format!(
        "Warning: chain `{chain}`: the target `{provider}/{}` names a model that the manifest of \
         kind `{kind}` does not list for {words}. Check the name: the gateway knows no limits of \
         such a model and calls the provider with it all the same.",
        shown(model)
    ))
}
