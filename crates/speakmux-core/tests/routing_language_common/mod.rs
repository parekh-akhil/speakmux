//! The configuration and helpers shared by the tests of the language of a
//! request and the chain that runs it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

use speakmux_core::config::{Config, load};
use speakmux_core::routing::language::{Choice, Named, Request, Source, choose};

pub const FILE: &str = r#"
[providers.groq]
credentials = ["env:K1"]

[server.auth]
enabled = false

[language.scripts]
devanagari = "hi"
gujarati = "gu"

[chains.speak]
kind = "tts"
deadline_ms = 1000
default_voice = "narrator"
default_language = "en"
[[chains.speak.steps]]
targets = ["groq/m"]
[chains.speak.languages]
ar = "speak-arabic"
ar-SA = "speak-saudi"
hi-IN = "speak-hindi"
gu = "speak-gujarati"
en = "speak-arabic"

[chains.speak-arabic]
kind = "tts"
deadline_ms = 1000
default_voice = "abdullah"
[[chains.speak-arabic.steps]]
targets = ["groq/m"]

[chains.speak-saudi]
kind = "tts"
deadline_ms = 1000
[[chains.speak-saudi.steps]]
targets = ["groq/m"]

[chains.speak-hindi]
kind = "tts"
deadline_ms = 1000
default_voice = "asha"
[[chains.speak-hindi.steps]]
targets = ["groq/m"]

[chains.speak-gujarati]
kind = "tts"
deadline_ms = 1000
[[chains.speak-gujarati.steps]]
targets = ["groq/m"]

[chains.plain]
kind = "tts"
deadline_ms = 1000
[[chains.plain.steps]]
targets = ["groq/m"]

[chains.hear]
kind = "stt"
deadline_ms = 1000
[[chains.hear.steps]]
targets = ["groq/m"]
[chains.hear.languages]
ar = "hear-arabic"

[chains.hear-arabic]
kind = "stt"
deadline_ms = 1000
[[chains.hear-arabic.steps]]
targets = ["groq/m"]
"#;

pub const HINDI: &str = "नमस्ते दुनिया, यह एक परीक्षा है";
pub const GUJARATI: &str = "નમસ્તે દુનિયા, આ એક કસોટી છે";
pub const ENGLISH: &str = "Hello world, this is a test";

pub fn config() -> Config {
    load(FILE, "config.toml").unwrap()
}

/// What a request for the chain `name` gets: sent language, text to speak.
pub fn speak<'a>(
    config: &'a Config,
    name: &'a str,
    sent: Option<&'a str>,
    text: &str,
) -> Choice<'a> {
    choose_for(config, name, sent, Request::Speech(text))
}

pub fn choose_for<'a>(
    config: &'a Config,
    name: &'a str,
    sent: Option<&'a str>,
    request: Request<'_>,
) -> Choice<'a> {
    let chain = &config.chains[name];
    choose(
        Named::Chain(name, chain),
        sent,
        request,
        &config.language,
        |other| config.chains.get(other),
    )
}

pub fn language(choice: &Choice<'_>) -> Option<(String, Source)> {
    choice
        .language
        .map(|found| (found.code.to_owned(), found.source))
}

pub fn sent(code: &str) -> Option<(String, Source)> {
    Some((code.to_owned(), Source::Sent))
}
