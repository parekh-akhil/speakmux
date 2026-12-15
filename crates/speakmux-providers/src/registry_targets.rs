//! Every provider a configuration asks for.

use std::collections::BTreeMap;

use speakmux_core::config::{Config, ProviderEntry, SecretSource, Strategy};
use speakmux_core::routing::chain::{Provider, Providers};
use speakmux_core::speech::{ProviderContext, http_client};

use super::models::known;
use super::{Built, Ready, RegistryError, RegistryErrorKind, RegistryErrors};

/// The built providers of a configuration: for each provider entry, one
/// [`Built`] per credential, in the order the entry lists its credentials.
///
/// A target of the routing code is an entry name, the index of a credential
/// and a model; the first two find its provider here. Its `Debug` output
/// shows the entry names and which sides each provider has, and no
/// credential.
#[derive(Debug, Clone)]
pub struct Targets {
    entries: BTreeMap<String, Entry>,
}

/// The providers of one entry, the order the entry wants among them and
/// the entry's kind.
#[derive(Debug, Clone)]
struct Entry {
    kind: String,
    strategy: Strategy,
    built: Vec<Built>,
}

impl Targets {
    /// The providers of the entry named `entry`, at the index of their
    /// credential. `None` when the configuration has no such entry.
    #[must_use]
    pub fn get(&self, entry: &str) -> Option<&[Built]> {
        self.entries.get(entry).map(|entry| entry.built.as_slice())
    }

    /// Every entry with its providers, in the order of the entry names.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &[Built])> {
        self.entries
            .iter()
            .map(|(name, entry)| (name.as_str(), entry.built.as_slice()))
    }

    /// The same providers in the form a chain is built from
    /// ([`Chain::from_config`](speakmux_core::routing::chain::Chain::from_config)): every
    /// entry under its name, with the entry's `strategy` and one provider
    /// per credential, in the order of the entry's credentials.
    ///
    /// Each entry carries the limits of every model its kind's manifest
    /// lists ([`Providers::with_model`]), so that a chain checks a request
    /// against them before it calls a target, whether the entry's `models`
    /// names the model or not. A model the manifest does not list, and every
    /// model of a kind that lists none (`openai_compatible`), has no limits.
    /// Voices are not asked for here: that takes a call to each provider
    /// ([`Providers::load_voices`]).
    #[must_use]
    pub fn providers(&self) -> Providers {
        self.entries
            .iter()
            .fold(Providers::new(), |providers, (name, entry)| {
                let credentials = entry
                    .built
                    .iter()
                    .map(|built| Provider {
                        stt: built.stt.clone(),
                        tts: built.tts.clone(),
                    })
                    .collect();
                let with_entry = providers.with(name, entry.strategy, credentials);
                known(&entry.kind)
                    .into_iter()
                    .fold(with_entry, |providers, model| {
                        providers.with_model(name, model)
                    })
            })
    }
}

/// Builds every provider `config` asks for: one per credential of each
/// provider entry. Each credential reference is resolved through `env`,
/// here and nowhere else. One HTTP client is built and shared by all of
/// them.
///
/// # Errors
///
/// Returns every problem of every entry, not only the first: an entry whose
/// `kind` no adapter has, an entry with a `base_url` its kind does not take
/// or without one its kind needs, an adapter that cannot be built, and each
/// credential whose variable is unset or empty
/// ([`RegistryErrorKind::SecretNotSet`]; the message names the variable).
/// Each of these names its entry. When the HTTP client cannot be built, that
/// is the only error and it names no entry. No message holds a secret.
pub fn targets(config: &Config, env: &dyn SecretSource) -> Result<Targets, RegistryErrors> {
    let http = http_client().map_err(|error| {
        RegistryErrors::new(vec![RegistryError::new(
            RegistryErrorKind::HttpClient,
            error.to_string(),
        )])
    })?;
    let mut errors = Vec::new();
    let entries = config
        .providers
        .iter()
        .map(|(name, entry)| {
            let built = entry_targets(entry, env, &http, &mut |error: RegistryError| {
                errors.push(error.about(name));
            });
            let entry = Entry {
                kind: entry.kind.clone(),
                strategy: entry.strategy,
                built,
            };
            (name.clone(), entry)
        })
        .collect();
    if errors.is_empty() {
        Ok(Targets { entries })
    } else {
        Err(RegistryErrors::new(errors))
    }
}

/// The providers of one entry. Each problem goes to `report`; the list is
/// complete when nothing was reported.
fn entry_targets(
    entry: &ProviderEntry,
    env: &dyn SecretSource,
    http: &reqwest::Client,
    report: &mut dyn FnMut(RegistryError),
) -> Vec<Built> {
    let ready = Ready::check(&entry.kind, entry.base_url.as_ref())
        .map_err(&mut *report)
        .ok();
    let mut built = Vec::new();
    for (index, reference) in entry.credentials.iter().enumerate() {
        let Ok(credential) = reference.resolve(env) else {
            report(RegistryError::new(
                RegistryErrorKind::SecretNotSet,
                format!(
                    "environment variable `{}`, credential {} of the entry, is not set or is \
                     empty",
                    reference.name(),
                    index + 1
                ),
            ));
            continue;
        };
        let Some(ready) = &ready else { continue };
        match ready.build(ProviderContext::new(http.clone(), credential)) {
            Ok(provider) => built.push(provider),
            Err(error) => report(error),
        }
    }
    built
}
