//! The provider registry: the one place that knows which adapter serves
//! which `kind` of a provider entry.
//!
//! [`build`] makes one provider from a kind, a base URL and a context.
//! [`targets`] makes every provider a configuration asks for, one per
//! credential of each entry, and is the only place where a credential
//! reference is resolved to its secret.
//!
//! Adding a provider is one entry in the table of kinds in this file: its
//! kind, the sides it serves (speech to text, text to speech), its manifest
//! and the function that builds it, which also says whether the kind takes a
//! base URL. [`sides`] gives the sides of a kind without building anything, so
//! that a configuration can be checked where its secrets are not set.
//! [`manifest`] gives the manifest of a kind, [`models`] the models a
//! provider entry may serve directly, with their limits, and
//! [`direct_models`] those of every entry of a configuration; [`lists`] says
//! whether a manifest lists a model.

#[path = "registry_error.rs"]
mod error;
#[path = "registry_models.rs"]
mod models;
#[path = "registry_targets.rs"]
mod targets;
#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;

use std::fmt;
use std::sync::Arc;

use speakmux_core::config::{ChainKind, LOCAL_KIND, is_shown_name};
use speakmux_core::speech::{
    OfferedModel, ProviderContext, ProviderError, SttProvider, TtsProvider,
};
use url::Url;

use crate::openai_compatible::{OpenAiCompatible, VendorOptions};
use crate::pass_through::Native;
use crate::{deepgram, gemini, gnani, groq, local, openai, openai_compatible, sarvam};

pub use error::{RegistryError, RegistryErrorKind, RegistryErrors};
pub use models::{
    bills_per_call, direct_models, known_models, lists, lists_per_key, live_price, manifest,
    models, price, usable_models,
};
pub use targets::{Targets, targets};

/// Builds an adapter at a base URL.
type BuildAt = fn(Url, ProviderContext) -> Result<Built, ProviderError>;

/// How the adapter of a kind is built, which is also what the kind makes of
/// a base URL.
enum Builder {
    /// The adapter knows its address. An entry of the kind must not set a
    /// base URL. The second function, when there is one, builds the adapter
    /// at another address: only a build with the `fake-addresses` feature,
    /// which the browser tests use and no release has, takes a base URL for
    /// the kind and builds it there.
    Fixed(
        fn(ProviderContext) -> Result<Built, ProviderError>,
        Option<BuildAt>,
    ),
    /// The adapter is told its address. An entry of the kind must set a base
    /// URL.
    AtBaseUrl(BuildAt),
}

/// Which sides a provider kind serves: what a chain may ask of a provider
/// entry of that kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sides {
    /// Whether the kind serves speech to text.
    pub stt: bool,
    /// Whether the kind serves text to speech.
    pub tts: bool,
}

impl Sides {
    /// Both sides.
    pub const BOTH: Self = Self {
        stt: true,
        tts: true,
    };

    /// Speech to text only.
    pub const STT: Self = Self {
        stt: true,
        tts: false,
    };

    /// Whether a chain of `kind` can use a provider with these sides.
    #[must_use]
    pub fn serves(self, kind: ChainKind) -> bool {
        match kind {
            ChainKind::Stt => self.stt,
            ChainKind::Tts => self.tts,
        }
    }
}

/// One kind the registry knows.
struct Kind {
    name: &'static str,
    /// The sides the adapter of the kind serves. A test builds every kind
    /// and holds this to what was built.
    sides: Sides,
    /// The text of the kind's `provider.toml`, the file the manifest checker
    /// reads. A test holds the two to each other.
    manifest: &'static str,
    builder: Builder,
    /// What an app may call of its own API.
    native: Option<Native>,
}

/// Every kind, in the order [`kinds`] lists them.
const TABLE: &[Kind] = &[
    Kind {
        name: "deepgram",
        sides: Sides::BOTH,
        manifest: include_str!("deepgram/provider.toml"),
        builder: Builder::Fixed(
            |context| Ok(Built::both(deepgram::provider(context)?)),
            Some(|base_url, context| Ok(Built::both(deepgram::provider_at(base_url, context)))),
        ),
        native: Some(deepgram::NATIVE),
    },
    Kind {
        name: "gemini",
        sides: Sides::BOTH,
        manifest: include_str!("gemini/provider.toml"),
        builder: Builder::Fixed(
            |context| Ok(Built::both(gemini::provider(context)?)),
            Some(|base_url, context| Ok(Built::both(gemini::provider_at(base_url, context)))),
        ),
        native: Some(gemini::NATIVE),
    },
    Kind {
        name: "gnani",
        sides: Sides::BOTH,
        manifest: include_str!("gnani/provider.toml"),
        builder: Builder::Fixed(
            |context| Ok(Built::both(gnani::provider(context)?)),
            Some(|base_url, context| Ok(Built::both(gnani::provider_at(base_url, context)))),
        ),
        native: Some(gnani::NATIVE),
    },
    Kind {
        name: "groq",
        sides: Sides::BOTH,
        manifest: include_str!("groq/provider.toml"),
        builder: Builder::Fixed(|context| Ok(Built::both(groq::provider(context)?)), None),
        native: Some(groq::NATIVE),
    },
    // It has no address and no key. What is built here refuses every request:
    // the running gateway puts in what runs the models, see the module.
    Kind {
        name: LOCAL_KIND,
        sides: Sides::BOTH,
        manifest: include_str!("local/provider.toml"),
        builder: Builder::Fixed(|_| Ok(Built::on_this_computer()), None),
        native: None,
    },
    // OpenAI's speech endpoint shuts down on 2027-01-06, so the kind serves
    // speech to text only; see the module.
    Kind {
        name: "openai",
        sides: Sides::STT,
        manifest: include_str!("openai/provider.toml"),
        builder: Builder::Fixed(
            |context| Ok(Built::stt(openai::provider(context)?)),
            Some(|base_url, context| Ok(Built::stt(openai::provider_at(base_url, context)))),
        ),
        native: Some(openai::NATIVE),
    },
    // A server that speaks the OpenAI API may offer either side or both,
    // and which it does cannot be known without calling it. The kind is
    // declared to serve both: a chain of either kind may name such an
    // entry, and a side the server lacks shows as an error of the call.
    Kind {
        name: "openai_compatible",
        sides: Sides::BOTH,
        manifest: include_str!("openai_compatible/provider.toml"),
        builder: Builder::AtBaseUrl(|base_url, context| {
            let options = VendorOptions::default();
            Ok(Built::both(OpenAiCompatible::new(
                base_url, context, options,
            )))
        }),
        native: Some(openai_compatible::NATIVE),
    },
    Kind {
        name: "sarvam",
        sides: Sides::BOTH,
        manifest: include_str!("sarvam/provider.toml"),
        builder: Builder::Fixed(
            |context| Ok(Built::both(sarvam::provider(context)?)),
            Some(|base_url, context| Ok(Built::both(sarvam::provider_at(base_url, context)))),
        ),
        native: Some(sarvam::NATIVE),
    },
];

/// The names in [`TABLE`].
const NAMES: [&str; TABLE.len()] = {
    let mut names = [""; TABLE.len()];
    let mut index = 0;
    while index < TABLE.len() {
        names[index] = TABLE[index].name;
        index += 1;
    }
    names
};

/// The kinds the registry can build, for error messages and for a report on
/// a configuration.
#[must_use]
pub fn kinds() -> &'static [&'static str] {
    &NAMES
}

/// The sides the adapter of `kind` serves, or `None` when no adapter has
/// that kind. Nothing is built and no credential is needed.
///
/// It is what [`build`] gives for the kind: a side that is `true` here is
/// `Some` in every [`Built`] of the kind, and the other way round.
///
/// `openai_compatible` is declared to serve both sides. A self-hosted
/// server of that kind may offer speech to text, text to speech or both,
/// and that cannot be known without calling it; a side such a server lacks
/// shows when a request is sent, not when the configuration is checked.
#[must_use]
pub fn sides(kind: &str) -> Option<Sides> {
    let found = TABLE.iter().find(|known| known.name == kind)?;
    Some(found.sides)
}

/// Whether `kind` needs a `base_url` (`true`) or has a fixed address
/// (`false`), or `None` when no adapter has that kind.
#[must_use]
pub fn needs_base_url(kind: &str) -> Option<bool> {
    let found = TABLE.iter().find(|known| known.name == kind)?;
    Some(matches!(found.builder, Builder::AtBaseUrl(_)))
}

/// Whether an entry of `kind` needs a key: `false` for the models on this
/// computer. `None` when no adapter has that kind.
#[must_use]
pub fn needs_key(kind: &str) -> Option<bool> {
    let found = TABLE.iter().find(|known| known.name == kind)?;
    Some(found.name != LOCAL_KIND)
}

/// The API of `kind`, as an app reaches it at `/passthrough/`. The models on
/// this computer have none.
fn native(kind: &str) -> Option<Native> {
    let found = TABLE.iter().find(|known| known.name == kind)?;
    found.native
}

/// One built provider: what it can do, each side behind the trait the
/// routing code calls. A side the adapter does not serve is `None`.
///
/// Cloning it is cheap: both sides are shared. Its `Debug` output says only
/// which sides it has, because an adapter holds a credential.
#[derive(Clone)]
pub struct Built {
    /// Speech to text, when the adapter serves it.
    pub stt: Option<Arc<dyn SttProvider>>,
    /// Text to speech, when the adapter serves it.
    pub tts: Option<Arc<dyn TtsProvider>>,
}

impl Built {
    /// An adapter that serves both sides.
    fn both<P: SttProvider + TtsProvider + 'static>(provider: P) -> Self {
        let provider = Arc::new(provider);
        Self {
            stt: Some(Arc::clone(&provider) as Arc<dyn SttProvider>),
            tts: Some(provider),
        }
    }

    /// The models on this computer, before there is something to run them.
    fn on_this_computer() -> Self {
        Self::both(local::Local::default())
    }

    /// An adapter that serves speech to text only.
    fn stt<P: SttProvider + 'static>(provider: P) -> Self {
        Self {
            stt: Some(Arc::new(provider)),
            tts: None,
        }
    }
}

impl fmt::Debug for Built {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Built")
            .field("stt", &self.stt.is_some())
            .field("tts", &self.tts.is_some())
            .finish()
    }
}

/// Builds the provider of `kind`.
///
/// `base_url` is the entry's base URL, if it sets one. `context` holds the
/// HTTP client and the credential the provider sends.
///
/// # Errors
///
/// Returns an error of kind [`RegistryErrorKind::UnknownKind`] when no
/// adapter has that kind; the message lists [`kinds`], and repeats `kind`
/// only when it is an ordinary, short name
/// ([`is_shown_name`]). Returns
/// [`RegistryErrorKind::BaseUrlMissing`] when the kind needs a base URL and
/// `base_url` is `None`, [`RegistryErrorKind::BaseUrlNotAllowed`] when the
/// kind has a fixed address and `base_url` is given, and
/// [`RegistryErrorKind::Adapter`] when the adapter cannot be built. No
/// message holds the base URL or the credential, and the error names no
/// entry.
pub fn build(
    kind: &str,
    base_url: Option<&Url>,
    context: ProviderContext,
) -> Result<Built, RegistryError> {
    Ready::check(kind, base_url)?.build(context)
}

/// Checks that `kind` is known and that `base_url` is what the kind takes,
/// without building anything. It needs no credential and resolves none, so
/// a configuration can be checked where its secrets are not set.
///
/// # Errors
///
/// Returns what [`build`] reports for the same kind and base URL, with the
/// same message: [`RegistryErrorKind::UnknownKind`],
/// [`RegistryErrorKind::BaseUrlMissing`] or
/// [`RegistryErrorKind::BaseUrlNotAllowed`]. The error names no entry and no
/// message holds the base URL. [`targets`] reports the same problems for an
/// entry of a configuration, with the name of the entry added.
pub fn check(kind: &str, base_url: Option<&Url>) -> Result<(), RegistryError> {
    Ready::check(kind, base_url).map(|_| ())
}

/// A kind and base URL that fit each other: all a provider needs but its
/// context.
enum Ready<'a> {
    Fixed(fn(ProviderContext) -> Result<Built, ProviderError>),
    AtBaseUrl(
        fn(Url, ProviderContext) -> Result<Built, ProviderError>,
        &'a Url,
    ),
}

impl<'a> Ready<'a> {
    /// Looks `kind` up and checks `base_url` against what the kind takes.
    fn check(kind: &str, base_url: Option<&'a Url>) -> Result<Self, RegistryError> {
        let Some(found) = TABLE.iter().find(|known| known.name == kind) else {
            return Err(unknown_kind(kind));
        };
        match (&found.builder, base_url) {
            (Builder::Fixed(build, _), None) => Ok(Self::Fixed(*build)),
            (Builder::AtBaseUrl(build), Some(base_url)) => Ok(Self::AtBaseUrl(*build, base_url)),
            (Builder::Fixed(_, Some(at)), Some(base_url)) if cfg!(feature = "fake-addresses") => {
                Ok(Self::AtBaseUrl(*at, base_url))
            }
            (Builder::Fixed(..), Some(_)) => Err(RegistryError::new(
                RegistryErrorKind::BaseUrlNotAllowed,
                format!(
                    "kind `{}` has a fixed address and takes no `base_url`",
                    found.name
                ),
            )),
            (Builder::AtBaseUrl(_), None) => Err(RegistryError::new(
                RegistryErrorKind::BaseUrlMissing,
                format!("kind `{}` needs a `base_url`", found.name),
            )),
        }
    }

    /// Builds the provider that sends the credential of `context`.
    fn build(&self, context: ProviderContext) -> Result<Built, RegistryError> {
        let built = match self {
            Self::Fixed(build) => build(context),
            Self::AtBaseUrl(build, base_url) => build((*base_url).clone(), context),
        };
        built.map_err(|error| {
            RegistryError::new(
                RegistryErrorKind::Adapter,
                format!("the adapter could not be built: {error}"),
            )
        })
    }
}

fn unknown_kind(kind: &str) -> RegistryError {
    let known = kinds()
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let message = if is_shown_name(kind) {
        format!("no adapter has the kind `{kind}`; the known kinds are {known}")
    } else {
        format!(
            "no adapter has the kind written, which is not shown because it may be a secret; \
             the known kinds are {known}"
        )
    };
    RegistryError::new(RegistryErrorKind::UnknownKind, message)
}

/// What a test of a key found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyTest {
    /// The provider accepted the key, with the models the key may use when
    /// the provider listed them ([`usable_models`]); `None` when the list
    /// was not read.
    Works(Option<Vec<OfferedModel>>),
    /// The provider rejected the key; its message, which holds no key.
    Rejected(String),
    /// The call did not say whether the key works: the provider could not
    /// be reached, or answered with another error. Its message.
    Unknown(String),
    /// The kind has no call that tests a key without a cost.
    NotOffered,
}

/// Tests the credential of `context` for an entry of `kind` at `base_url`
/// with a call that costs nothing, such as the list of models; never a paid
/// call. The call leaves through the HTTP client of `context`.
///
/// # Errors
///
/// What [`build`] refuses of the kind and base URL.
pub async fn test_key(
    kind: &str,
    base_url: Option<&Url>,
    context: ProviderContext,
) -> Result<KeyTest, RegistryError> {
    let built = build(kind, base_url, context)?;
    let checked = match (&built.stt, &built.tts) {
        (Some(stt), _) => stt.check_key().await,
        (None, Some(tts)) => tts.check_key().await,
        (None, None) => None,
    };
    Ok(match checked {
        None => KeyTest::NotOffered,
        Some(Ok(check)) => KeyTest::Works(
            check
                .models
                .map(|offered| models::usable_models(kind, &offered)),
        ),
        Some(Err(error)) if error.kind() == speakmux_core::speech::ErrorKind::Auth => {
            KeyTest::Rejected(error.to_string())
        }
        Some(Err(error)) => KeyTest::Unknown(error.to_string()),
    })
}

/// The day the tests read prices on: after every price change a manifest
/// lists, so a test sees the latest price.
#[cfg(test)]
pub(crate) const PRICED_ON: speakmux_core::manifest::Date =
    speakmux_core::manifest::Date::constant(2030, 1, 1);

/// What `price` gives for `audio_seconds` of audio or `characters` of text
/// on `kind`, unprompted, with no tokens; rupees at 100 to the dollar.
#[cfg(test)]
pub(crate) fn cost(
    price: &speakmux_core::manifest::Price,
    kind: speakmux_core::manifest::Kind,
    audio_seconds: Option<f64>,
    characters: Option<u64>,
) -> Option<f64> {
    let billed = speakmux_core::manifest::Billed {
        kind,
        audio_seconds,
        characters,
        tokens: None,
        prompted: false,
    };
    price.estimate(&billed, 100.0).map(|estimate| estimate.usd)
}
