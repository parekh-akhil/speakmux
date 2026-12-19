//! One provider entry in the report of `speakmux check-config`.

use speakmux_core::config::{ProviderEntry, SecretSource, is_shown_model};
use speakmux_core::routing::chain::ModelInfo;

use super::is_set;
use super::section::Lines;

/// One provider entry: its kind, base URL, strategy, each credential by the
/// name of its variable and whether `env` has it set, the lists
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
    } = entry;
    lines.add(1, name);
    lines.add(2, &format!("kind = \"{kind}\""));
    if let Some(display_name) = display_name {
        lines.add(2, &format!("display_name = {display_name:?}"));
    }
    if let Some(base_url) = base_url {
        lines.add(2, &format!("base_url = \"{base_url}\""));
    }
    lines.add(2, &format!("strategy = \"{strategy}\""));
    lines.add(2, &format!("credentials ({}):", credentials.len()));
    for credential in credentials {
        lines.add(3, &is_set(credential, env));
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

/// What a report prints in place of a model that may be a secret.
const HIDDEN_MODEL: &str = "(a model not shown because it may be a secret)";

/// `model` as the report prints it: as written when it may be shown
/// ([`is_shown_model`]), else [`HIDDEN_MODEL`].
pub(super) fn shown(model: &str) -> &str {
    if is_shown_model(model) {
        model
    } else {
        HIDDEN_MODEL
    }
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
