//! One provider entry in the report of `speakmux check-config`.

use speakmux_core::config::{Passthrough, ProviderEntry, SecretSource};
use speakmux_core::routing::chain::ModelInfo;
use speakmux_providers::check;

use super::is_set;
use super::section::Lines;

/// One provider entry: its kind, base URL, strategy, each credential by the
/// name of its variable, whether `env` has it set and the proxy it has of its
/// own, the proxy of the entry, what pass-through reaches when it is on, the lists
/// `stt_models` and `tts_models` it writes, and the models of `direct`.
pub(super) fn provider(
    name: &str,
    entry: &ProviderEntry,
    env: &dyn SecretSource,
    direct: Option<&Vec<ModelInfo>>,
    lines: &mut Lines,
) {
    let ProviderEntry {
        kind,
        base_url,
        credentials,
        strategy,
        stt_models,
        tts_models,
        display_name,
        proxy,
        key_proxies,
        passthrough,
    } = entry;
    lines.add(1, name);
    lines.add(2, &format!("kind = \"{kind}\""));
    if let Some(display_name) = display_name {
        lines.add(2, &format!("display_name = {display_name:?}"));
    }
    if let Some(base_url) = base_url {
        lines.add(2, &format!("base_url = \"{base_url}\""));
    }
    if entry.is_local() {
        lines.add(2, "runs on this computer, no key");
    } else {
        lines.add(2, &format!("strategy = \"{strategy}\""));
        lines.add(2, &format!("credentials ({}):", credentials.len()));
    }
    for credential in credentials {
        let own = key_proxies.get(credential);
        let own = own.map_or_else(String::new, |own| format!(", proxy = {:?}", own.name()));
        lines.add(3, &format!("{}{own}", is_set(credential, env)));
    }
    if let Some(proxy) = proxy {
        lines.add(2, &format!("proxy = {:?}", proxy.name()));
    }
    if *passthrough != Passthrough::Off {
        lines.add(2, &format!("passthrough = \"{}\"", passthrough.name()));
    }
    for (list, models) in [("stt_models", stt_models), ("tts_models", tts_models)] {
        if let Some(models) = models {
            listed(&format!("{list} ({})", models.len()), models, lines);
        }
    }
    if let Some(models) = direct {
        direct_models(name, models, lines);
    }
}

/// `model` as the report prints it: [`check::shown`].
pub(super) fn shown(model: &str) -> &str {
    check::shown(model)
}

/// A heading and the models under it, each [`shown`]; the heading alone,
/// without a colon, when there is no model.
fn listed(heading: &str, models: &[String], lines: &mut Lines) {
    if models.is_empty() {
        lines.add(2, heading);
        return;
    }
    lines.add(2, &format!("{heading}:"));
    for model in models {
        lines.add(3, shown(model));
    }
}

/// The models a request may name directly as `name/model`, each once with
/// the sides it serves, in the order the registry gives them, each
/// [`shown`].
fn direct_models(name: &str, models: &[ModelInfo], lines: &mut Lines) {
    let mut served: Vec<(&str, Vec<&str>)> = Vec::new();
    for model in models {
        match served.iter_mut().find(|(id, _)| *id == model.id) {
            Some((_, sides)) => sides.push(model.kind.name()),
            None => served.push((&model.id, vec![model.kind.name()])),
        }
    }
    if served.is_empty() {
        lines.add(2, "direct models (0)");
        return;
    }
    lines.add(2, &format!("direct models ({}):", served.len()));
    for (id, sides) in served {
        lines.add(3, &format!("{name}/{} ({})", shown(id), sides.join(", ")));
    }
}
