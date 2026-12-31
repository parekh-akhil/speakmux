//! `[agents.<name>]`: voice agents, each a person's speech turned into text,
//! an answer of a language model and the answer spoken. The reasons for the
//! rules are in decision record 0021.

use std::collections::{BTreeMap, BTreeSet};

use toml::Spanned;
use url::Url;

use super::chain_languages::Facts;
use super::chains;
use super::error::Findings;
use super::language_check::code_of;
use super::names::{entry_name, is_model, is_shown_name, quoted, shown, voice};
use super::providers::forbidden_parts;
use super::raw::{RawAgent, RawChain, RawLlm};
use super::{
    ChainKind, Config, ConfigErrorKind, MAX_MODEL_LENGTH, ProxyChoice, ProxyRoute, SecretRef,
    TargetRef, proxies,
};

/// The most characters `instructions` of an agent may have.
pub const MAX_INSTRUCTIONS_LENGTH: usize = 16_000;

/// The path a language model takes a conversation at, added to `base_url`.
const CHAT_PATH: &str = "chat/completions";

/// `[agents.<name>]`: who listens, who answers and who speaks in a spoken
/// conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentConfig {
    /// What turns the person's speech into text: a chain of speech to text,
    /// or a model as `provider/model`.
    pub listen: Voicing,
    /// What speaks the answers: a chain of text to speech, or a model as
    /// `provider/model`.
    pub speak: Voicing,
    /// The voice of the answers. `None` only when `speak` is a chain with a
    /// `default_voice`, which is then used.
    pub voice: Option<String>,
    /// The language of the conversation, for both sides. `None` leaves it
    /// to the chains.
    pub language: Option<String>,
    /// What the language model is told about its task.
    pub instructions: Option<String>,
    /// `[agents.<name>.llm]`: the language model that answers.
    pub llm: LlmConfig,
}

/// What one side of an agent is done by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Voicing {
    /// A chain of the file, by name.
    Chain(String),
    /// One model of a provider entry.
    Model(TargetRef),
}

impl Voicing {
    /// The name a request gives it as its `model`.
    #[must_use]
    pub fn model(&self) -> String {
        match self {
            Self::Chain(name) => name.clone(),
            Self::Model(TargetRef { provider, model }) => format!("{provider}/{model}"),
        }
    }
}

/// `[agents.<name>.llm]`: a language model behind the chat completions API of
/// OpenAI, which most services and local programs offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmConfig {
    /// Its address as the file writes it, up to and without
    /// `/chat/completions`.
    pub base_url: Url,
    /// The model it is asked for.
    pub model: String,
    /// The key it is called with. `None` sends none: a program on this
    /// computer usually needs none.
    pub key: Option<SecretRef>,
    /// The proxy it is reached through, or `None` to go by `[network]`.
    pub proxy: Option<ProxyChoice>,
}

impl LlmConfig {
    /// Where a conversation is sent: `/chat/completions` below `base_url`, or
    /// `base_url` itself when it ends with that.
    #[must_use]
    pub fn address(&self) -> Url {
        let path = self.base_url.path().trim_end_matches('/');
        let mut address = self.base_url.clone();
        if !path.ends_with(CHAT_PATH) {
            address.set_path(&format!("{path}/{CHAT_PATH}"));
        }
        address
    }
}

impl Config {
    /// How a call of the language model `llm` leaves: by its `proxy`, else as
    /// a call to its address does ([`route_to`](Self::route_to)).
    #[must_use]
    pub fn route_of_llm<'a>(&'a self, llm: &'a LlmConfig) -> ProxyRoute<'a> {
        llm.proxy
            .as_ref()
            .map_or_else(|| self.route_to(Some(&llm.base_url)), ProxyChoice::route)
    }
}

/// What the check of an agent needs to know of the rest of the file.
pub(super) struct Around<'a> {
    /// The names of the provider entries.
    pub providers: &'a BTreeSet<&'a str>,
    /// The names of the proxies.
    pub proxies: &'a BTreeSet<&'a str>,
    /// The kind of each chain.
    pub facts: &'a BTreeMap<&'a str, Facts>,
    /// The chains as they are written.
    pub chains: &'a BTreeMap<Spanned<String>, RawChain>,
}

/// The agents of the file. One that is refused is left out, and a finding
/// says why.
pub(super) fn agents(
    raw: &BTreeMap<Spanned<String>, Spanned<RawAgent>>,
    around: &Around<'_>,
    out: &mut Findings,
) -> BTreeMap<String, AgentConfig> {
    raw.iter()
        .filter_map(|(name, raw)| Some((name.get_ref().clone(), agent(name, raw, around, out)?)))
        .collect()
}

fn agent(
    name: &Spanned<String>,
    table: &Spanned<RawAgent>,
    around: &Around<'_>,
    out: &mut Findings,
) -> Option<AgentConfig> {
    entry_name(name, "the name of an agent", out);
    if around.facts.contains_key(name.get_ref().as_str()) {
        out.push(
            name.span().start,
            ConfigErrorKind::Duplicate,
            "an agent has the name of a chain; an app names either one as its `model`, so each \
             name can stand for one of them only"
                .to_owned(),
        );
    }
    let at = table.span().start;
    let raw = table.get_ref();
    let listen = side(
        at,
        "listen",
        raw.listen.as_ref(),
        ChainKind::Stt,
        around,
        out,
    );
    let speak = side(at, "speak", raw.speak.as_ref(), ChainKind::Tts, around, out);
    let voice = match &raw.voice {
        Some(raw) => voice(raw.span().start, raw.get_ref(), out),
        None => {
            if speak
                .as_ref()
                .is_some_and(|speak| !has_voice(speak, around))
            {
                out.push(
                    at,
                    ConfigErrorKind::MissingKey,
                    "an agent needs a `voice`, unless `speak` names a chain with a \
                     `default_voice`"
                        .to_owned(),
                );
            }
            None
        }
    };
    let language = raw.language.as_ref().and_then(|raw| code_of(raw, out));
    let instructions = raw
        .instructions
        .as_ref()
        .and_then(|raw| instructions(raw, out));
    let llm = match &raw.llm {
        Some(raw) => llm(raw, around.proxies, out),
        None => {
            out.push(
                at,
                ConfigErrorKind::MissingKey,
                "an agent needs a table `llm` with the `base_url` and the `model` of the \
                 language model that answers"
                    .to_owned(),
            );
            None
        }
    };
    Some(AgentConfig {
        listen: listen?,
        speak: speak?,
        voice,
        language,
        instructions,
        llm: llm?,
    })
}

/// Whether `speak` has a voice of its own.
fn has_voice(speak: &Voicing, around: &Around<'_>) -> bool {
    let Voicing::Chain(name) = speak else {
        return false;
    };
    around
        .chains
        .iter()
        .any(|(known, chain)| known.get_ref() == name && chain.default_voice.is_some())
}

/// What `key` of an agent names: a chain of the kind `kind`, or a model of a
/// provider entry.
fn side(
    at: usize,
    key: &str,
    raw: Option<&Spanned<String>>,
    kind: ChainKind,
    around: &Around<'_>,
    out: &mut Findings,
) -> Option<Voicing> {
    let Some(raw) = raw else {
        out.push(
            at,
            ConfigErrorKind::MissingKey,
            format!(
                "an agent needs `{key}`: the name of a chain of the kind \"{kind}\", or a model \
                 written `provider/model`"
            ),
        );
        return None;
    };
    let name = raw.get_ref().as_str();
    if name.contains('/') {
        return chains::target(raw, around.providers, out).map(Voicing::Model);
    }
    let (found, message) = match around.facts.get(name).map(|facts| facts.kind) {
        Some(Some(theirs)) if theirs != kind => (
            ConfigErrorKind::WrongChainKind,
            format!(
                "`{key}` of an agent must name a chain of the kind \"{kind}\"; the chain it names \
                 has the kind \"{theirs}\""
            ),
        ),
        // A chain whose own `kind` is wrong has a finding of its own.
        Some(_) => return Some(Voicing::Chain(name.to_owned())),
        None => (
            ConfigErrorKind::UnknownChain,
            unknown_chain(key, name, kind, around),
        ),
    };
    out.push(raw.span().start, found, message);
    None
}

/// The message for a side that names no chain of the file.
fn unknown_chain(key: &str, name: &str, kind: ChainKind, around: &Around<'_>) -> String {
    let named = shown(name).map_or_else(
        || {
            format!(
                "the chain `{key}` names, which is not shown because it may be a secret, is not \
                 defined"
            )
        },
        |name| format!("`{key}` names the chain {name}, which is not defined"),
    );
    let listed = quoted(
        around
            .facts
            .iter()
            .filter(|(name, facts)| facts.kind == Some(kind) && is_shown_name(name))
            .map(|(name, _)| *name),
    );
    if listed.is_empty() {
        named
    } else {
        format!("{named}; the chains of the kind \"{kind}\" are {listed}")
    }
}

/// What the owner tells the model. The finding does not repeat it.
fn instructions(raw: &Spanned<String>, out: &mut Findings) -> Option<String> {
    let text = raw.get_ref().trim();
    if (1..=MAX_INSTRUCTIONS_LENGTH).contains(&text.chars().count()) {
        return Some(text.to_owned());
    }
    out.push(
        raw.span().start,
        ConfigErrorKind::OutOfRange,
        format!(
            "`instructions` of an agent must have 1 to {MAX_INSTRUCTIONS_LENGTH} characters that \
             are not only whitespace"
        ),
    );
    None
}

fn llm(table: &Spanned<RawLlm>, names: &BTreeSet<&str>, out: &mut Findings) -> Option<LlmConfig> {
    let raw = table.get_ref();
    let mut missing = |key: &str, example: &str| {
        out.push(
            table.span().start,
            ConfigErrorKind::MissingKey,
            format!("`llm` of an agent needs a `{key}`, such as `{example}`"),
        );
    };
    if raw.base_url.is_none() {
        missing("base_url", "http://localhost:11434/v1");
    }
    if raw.model.is_none() {
        missing("model", "llama3.2");
    }
    let base_url = raw.base_url.as_ref().and_then(|raw| base_url(raw, out));
    let model = raw.model.as_ref().and_then(|raw| model(raw, out));
    let key = raw.key.as_ref().and_then(|raw| key(raw, out));
    let proxy = proxies::choice(raw.proxy.as_ref(), names, out);
    Some(LlmConfig {
        base_url: base_url?,
        model: model?,
        key,
        proxy,
    })
}

/// The address of a language model. No finding repeats what is written,
/// because an address can carry a key.
fn base_url(raw: &Spanned<String>, out: &mut Findings) -> Option<Url> {
    let url = Url::parse(raw.get_ref())
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
        .filter(|url| forbidden_parts(url).is_empty());
    if url.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidUrl,
            "`base_url` of `llm` must be `http://` or `https://`, a host and, when needed, a \
             port and a path, without a user name, a password, a query or a fragment: a key \
             belongs in `key`, as `env:NAME`; what is written here is not shown"
                .to_owned(),
        );
    }
    url
}

fn model(raw: &Spanned<String>, out: &mut Findings) -> Option<String> {
    if is_model(raw.get_ref()) {
        return Some(raw.get_ref().clone());
    }
    out.push(
        raw.span().start,
        ConfigErrorKind::InvalidModel,
        format!(
            "`model` of `llm` must have 1 to {MAX_MODEL_LENGTH} characters without whitespace, \
             control characters, invisible format characters or an empty part between two `/`; \
             what is written here is not shown"
        ),
    );
    None
}

/// The key of a language model. The finding does not repeat what is written,
/// because text that is not a reference may be the key itself.
fn key(raw: &Spanned<String>, out: &mut Findings) -> Option<SecretRef> {
    let found = SecretRef::parse(raw.get_ref());
    if found.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidSecretRef,
            "`key` of `llm` must be written `env:NAME` or `secret:NAME`; what is written here is \
             not shown because it may be a secret"
                .to_owned(),
        );
    }
    found
}
