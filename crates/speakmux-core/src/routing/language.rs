//! The language of one request and the chain that runs it.
//!
//! [`choose`] is the one rule of both. The language comes in this order: the
//! `language` the client sent (an empty one counts as not sent), for speech
//! the language found from the script of the text when `[language] detect` is
//! on, the `default_language` of the chain the request named, and none. A
//! request for transcription has only the one the client sent. A model named
//! directly, as `provider/model`, has the sent or the found language: it has
//! no chain, so no default language and no default voice.
//!
//! The chain that runs is the one `languages` of the named chain gives for
//! the language ([`ByLanguage::get`](crate::config::ByLanguage::get): the
//! whole code, else its first part), else the named chain itself. That is
//! one hop: the chain found is not asked for `languages` again, the
//! configuration forbids them there. The default voice that holds is the
//! `default_voice` of the chain that runs, else that of the named chain,
//! else none.
//!
//! The text is looked at only when the client sent no language, and only for
//! speech. Nothing here holds the text, its [`Debug`] output included, or
//! refuses a request: what the language means to a target is for the check
//! of the [`limits`](super::limits).

use std::fmt;

use crate::config::{ChainConfig, LanguageConfig, is_language_code};
use crate::speech::{LengthOnly, detect};

/// What a request asks for, as far as its language goes. Its [`Debug`]
/// output gives the length of the text, not what it says.
#[derive(Clone, Copy)]
pub enum Request<'t> {
    /// To speak this text.
    Speech(&'t str),
    /// To transcribe a clip.
    Transcription,
}

impl fmt::Debug for Request<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Speech(text) => f.debug_tuple("Speech").field(&LengthOnly(text)).finish(),
            Self::Transcription => f.write_str("Transcription"),
        }
    }
}

/// The chain a request names, with the part of its configuration that
/// matters here.
#[derive(Debug, Clone, Copy)]
pub enum Named<'a> {
    /// A chain of the configuration: its name and its settings.
    Chain(&'a str, &'a ChainConfig),
    /// A `provider/model` named directly: its name. It has no settings of a
    /// chain, so nothing is chosen for it and no default applies.
    Direct(&'a str),
}

/// Where the language of a request came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The client sent it.
    Sent,
    /// It was found from the script of the text to speak.
    Found,
    /// It is the `default_language` of the chain the request named.
    Default,
}

/// The language of a request and where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language<'a> {
    /// The code: as the client wrote it when [`Source::Sent`], else as the
    /// configuration has it. A code the client sent is not checked for form.
    pub code: &'a str,
    /// Where the code came from.
    pub source: Source,
}

impl<'a> Language<'a> {
    /// The code when a header or a log line may show it: always for one of
    /// the configuration, and for one the client sent only when it has the
    /// form of a language code ([`is_language_code`]). Anything else may be a
    /// secret sent in the wrong field.
    #[must_use]
    pub fn shown(&self) -> Option<&'a str> {
        match self.source {
            Source::Sent => is_language_code(self.code).then_some(self.code),
            Source::Found | Source::Default => Some(self.code),
        }
    }
}

/// What [`choose`] finds for one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice<'a> {
    /// The language of the request, when it is known.
    pub language: Option<Language<'a>>,
    /// The name of the chain to run: the chain `languages` gives for the
    /// language, else the named chain, or the model named directly.
    pub chain: &'a str,
    /// The voice to use when the request names none: that of the chain that
    /// runs, else that of the named chain. None for a model named directly,
    /// for transcription, and when neither chain has one.
    pub default_voice: Option<&'a str>,
}

/// Finds the language of a request and the chain that runs it.
///
/// `sent` is the `language` the client sent, and `request` what it asks
/// for. `settings` is `[language]`, and `chains` gives the settings of a
/// chain by name; it is called at most once, for the chain `languages`
/// names, to read its `default_voice`, and never for a model named directly.
/// A name it does not know leaves the voice of the named chain.
///
/// The text is read only when `sent` is absent or empty, for speech, and
/// only when `detect` of `settings` is on. For transcription nothing is
/// found and `default_language` and `default_voice` do not apply: the
/// language is the one sent, or none.
///
/// This does not fail and does not allocate: the results borrow the inputs.
#[must_use]
pub fn choose<'a>(
    named: Named<'a>,
    sent: Option<&'a str>,
    request: Request<'_>,
    settings: &'a LanguageConfig,
    chains: impl Fn(&str) -> Option<&'a ChainConfig>,
) -> Choice<'a> {
    let (name, config) = match named {
        Named::Chain(name, config) => (name, Some(config)),
        Named::Direct(name) => (name, None),
    };
    let language = language_of(sent, request, settings, config);
    let chosen = config
        .zip(language)
        .and_then(|(config, language)| config.languages.get(language.code))
        .map(String::as_str);
    let voice = |chain: &'a ChainConfig| chain.default_voice.as_deref();
    let default_voice = match request {
        Request::Speech(_) => chosen
            .and_then(&chains)
            .and_then(voice)
            .or_else(|| config.and_then(voice)),
        Request::Transcription => None,
    };
    Choice {
        language,
        chain: chosen.unwrap_or(name),
        default_voice,
    }
}

/// The language by the order of the module: sent, found, default.
fn language_of<'a>(
    sent: Option<&'a str>,
    request: Request<'_>,
    settings: &'a LanguageConfig,
    config: Option<&'a ChainConfig>,
) -> Option<Language<'a>> {
    let language = |code, source| Some(Language { code, source });
    if let Some(code) = sent.filter(|code| !code.is_empty()) {
        return language(code, Source::Sent);
    }
    let Request::Speech(text) = request else {
        return None;
    };
    match detect(text, settings) {
        Some(code) => language(code, Source::Found),
        None => language(config?.default_language.as_deref()?, Source::Default),
    }
}
