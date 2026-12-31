//! The voice agents in the report of `speakmux check-config`.

use speakmux_core::config::{
    AgentConfig, Config, HIDDEN_VOICE, LlmConfig, SecretSource, Voicing, is_shown_model,
    is_shown_voice,
};
use speakmux_providers::check::HIDDEN_MODEL;

use super::is_set;
use super::section::Lines;

/// `[agents]`: each agent with who listens, who answers and who speaks. A
/// file without agents gets no lines. What the owner tells the language
/// model is counted and not shown.
pub(super) fn agents(config: &Config, env: &dyn SecretSource, lines: &mut Lines) {
    if config.agents.is_empty() {
        return;
    }
    lines.blank();
    lines.add(0, &format!("Voice agents ({})", config.agents.len()));
    for (name, agent) in &config.agents {
        let AgentConfig {
            listen,
            speak,
            voice,
            language,
            instructions,
            llm,
        } = agent;
        let LlmConfig {
            base_url,
            model,
            key,
            proxy,
        } = llm;
        lines.blank();
        lines.add(1, name);
        lines.add(2, &format!("listen = \"{}\"", shown(listen)));
        lines.add(2, &format!("speak = \"{}\"", shown(speak)));
        match voice {
            Some(voice) if is_shown_voice(voice) => lines.add(2, &format!("voice = {voice:?}")),
            Some(_) => lines.add(2, &format!("voice = {HIDDEN_VOICE}")),
            None => lines.add(2, "voice not set: the default_voice of the chain is used"),
        }
        if let Some(language) = language {
            lines.add(2, &format!("language = {language:?}"));
        }
        if let Some(instructions) = instructions {
            let count = instructions.chars().count();
            lines.add(2, &format!("instructions ({count} characters, not shown)"));
        }
        lines.add(2, &format!("llm.base_url = \"{base_url}\""));
        lines.add(2, &format!("llm.model = \"{}\"", shown_model(model)));
        match key {
            Some(key) => lines.add(2, &format!("llm.key {}", is_set(key, env))),
            None => lines.add(2, "llm.key not set: none is sent"),
        }
        if let Some(proxy) = proxy {
            lines.add(2, &format!("llm.proxy = {:?}", proxy.name()));
        }
    }
}

fn shown(side: &Voicing) -> String {
    match side {
        Voicing::Chain(name) => name.clone(),
        Voicing::Model(target) => format!("{}/{}", target.provider, shown_model(&target.model)),
    }
}

fn shown_model(model: &str) -> &str {
    if is_shown_model(model) {
        model
    } else {
        HIDDEN_MODEL
    }
}
