//! `[agents.<name>]`: the voice agents of a file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::collections::BTreeMap;

use config_common::{errors, single};
use speakmux_core::config::edit::{Change, apply};
use speakmux_core::config::{ConfigErrorKind, ProxyRoute, Voicing, load};

/// Two chains, on lines 1 to 14. An agent starts on line 15.
const CHAINS: &str = "[providers.groq]
credentials = [\"env:GROQ_KEY\"]
[chains.hear]
kind = \"stt\"
deadline_ms = 1000
[[chains.hear.steps]]
targets = [\"groq/whisper\"]
[chains.say]
kind = \"tts\"
deadline_ms = 1000
default_voice = \"troy\"
[[chains.say.steps]]
targets = [\"groq/orpheus\"]

";

const LLM: &str = "[agents.helper.llm]\nbase_url = \"http://localhost:11434/v1\"\n\
                   model = \"llama3.2\"\n";

fn agent(body: &str) -> String {
    format!("{CHAINS}[agents.helper]\n{body}{LLM}")
}

#[test]
fn a_file_without_agents_has_none() {
    assert!(load("", "config.toml").unwrap().agents.is_empty());
}

#[test]
fn an_agent_needs_two_sides_and_a_language_model() {
    let text = agent("listen = \"hear\"\nspeak = \"say\"\n");
    let config = load(&text, "config.toml").unwrap();

    let helper = &config.agents["helper"];
    assert_eq!(helper.listen, Voicing::Chain("hear".to_owned()));
    assert_eq!(helper.speak.model(), "say");
    assert_eq!(helper.voice, None);
    assert_eq!(helper.instructions, None);
    assert_eq!(
        helper.llm.address().as_str(),
        "http://localhost:11434/v1/chat/completions"
    );
    assert_eq!(helper.llm.key, None);
    assert!(config.environment_variables().contains("GROQ_KEY"));
}

#[test]
fn every_field_is_read() {
    let text = format!(
        "{CHAINS}[proxies.office]\nurl = \"http://proxy.example:3128\"\n\
         [agents.helper]\nlisten = \"groq/whisper\"\n\
         speak = \"groq/orpheus\"\nvoice = \"tara\"\nlanguage = \"hi\"\n\
         instructions = \" Be kind. \"\n\
         llm = {{ base_url = \"https://llm.example/v1/chat/completions\", model = \"org/m-1\", \
         key = \"env:LLM_KEY\", proxy = \"office\" }}\n"
    );
    let config = load(&text, "config.toml").unwrap();

    let helper = &config.agents["helper"];
    assert_eq!(helper.listen.model(), "groq/whisper");
    assert_eq!(helper.voice.as_deref(), Some("tara"));
    assert_eq!(helper.language.as_deref(), Some("hi"));
    assert_eq!(helper.instructions.as_deref(), Some("Be kind."));
    assert_eq!(
        helper.llm.address().as_str(),
        "https://llm.example/v1/chat/completions"
    );
    assert_eq!(
        config.route_of_llm(&helper.llm),
        ProxyRoute::Named("office")
    );
    assert!(config.environment_variables().contains("LLM_KEY"));
}

#[test]
fn a_key_that_is_not_set_is_a_problem_of_serving() {
    let text = agent("listen = \"hear\"\nspeak = \"say\"\n") + "key = \"env:LLM_KEY\"\n";
    let config = load(&text, "config.toml").unwrap();
    let env = BTreeMap::from([("GROQ_KEY".to_owned(), "k".to_owned())]);

    let problems = config.serving_problems(&text, "config.toml", &env);

    let ours: Vec<_> = problems
        .iter()
        .filter(|problem| problem.kind == ConfigErrorKind::SecretNotSet)
        .collect();
    assert_eq!(ours.len(), 1, "{problems:?}");
    assert!(ours[0].message.contains("agent `helper`"), "{}", ours[0]);
    assert!(ours[0].message.contains("LLM_KEY"), "{}", ours[0]);
}

#[test]
fn a_side_must_be_a_chain_of_its_kind_or_a_model() {
    let wrong = agent("listen = \"say\"\nspeak = \"say\"\n");
    single(&wrong, ConfigErrorKind::WrongChainKind, 16);

    let unknown = agent("listen = \"heer\"\nspeak = \"say\"\n");
    let error = single(&unknown, ConfigErrorKind::UnknownChain, 16);
    assert!(error.message.contains("`hear`"), "{error}");
    assert!(!error.message.contains("`say`"), "{error}");

    let provider = agent("listen = \"nobody/whisper\"\nspeak = \"say\"\n");
    single(&provider, ConfigErrorKind::UnknownProvider, 16);
}

#[test]
fn a_model_that_speaks_needs_a_voice() {
    let text = agent("listen = \"hear\"\nspeak = \"groq/orpheus\"\n");
    let error = single(&text, ConfigErrorKind::MissingKey, 15);
    assert!(error.message.contains("voice"), "{error}");
}

#[test]
fn what_is_missing_is_named() {
    let found = errors(&format!("{CHAINS}[agents.helper]\n"));
    let messages: Vec<_> = found.iter().map(|error| error.message.as_str()).collect();
    assert_eq!(found.len(), 3, "{messages:?}");
    for (message, key) in messages.iter().zip(["`listen`", "`speak`", "`llm`"]) {
        assert!(message.contains(key), "{message}");
    }

    let bare = format!(
        "{CHAINS}[agents.helper]\nlisten = \"hear\"\nspeak = \"say\"\n[agents.helper.llm]\n"
    );
    assert_eq!(errors(&bare).len(), 2);
}

#[test]
fn an_agent_and_a_chain_share_no_name() {
    let text = agent("listen = \"hear\"\nspeak = \"say\"\n").replace("agents.helper", "agents.say");
    single(&text, ConfigErrorKind::Duplicate, 15);
}

#[test]
fn a_key_in_the_wrong_place_is_not_shown() {
    let base = agent("listen = \"hear\"\nspeak = \"say\"\n");
    for (text, kind) in [
        (
            format!("{base}key = \"sk-secret-1\"\n"),
            ConfigErrorKind::InvalidSecretRef,
        ),
        (
            base.replace("http://localhost", "http://u:sk-secret-1@localhost"),
            ConfigErrorKind::InvalidUrl,
        ),
        (
            base.replace("llama3.2", "sk-secret-1 x"),
            ConfigErrorKind::InvalidModel,
        ),
    ] {
        let found = errors(&text);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].kind, kind);
        assert!(!found[0].message.contains("secret-1"), "{}", found[0]);
    }
}

#[test]
fn changes_of_the_web_page_reach_an_agent() {
    let text = agent("listen = \"hear\"\nspeak = \"say\"\nvoice = \"kind\"\n")
        + "key = \"env:LLM_KEY\"\n[voices.aliases.kind]\ngroq = \"troy\"\n";
    let changes = [
        Change::ImportKey {
            name: "LLM_KEY".to_owned(),
        },
        Change::RenameAlias {
            from: "kind".to_owned(),
            to: "calm".to_owned(),
        },
    ];

    let changed = apply(&text, &changes).unwrap();

    assert!(changed.contains("key = \"secret:LLM_KEY\""), "{changed}");
    assert!(changed.contains("voice = \"calm\""), "{changed}");
}
