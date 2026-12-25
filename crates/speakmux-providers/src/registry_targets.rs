//! Every provider a configuration asks for.

use std::collections::BTreeMap;
use std::sync::Arc;

use speakmux_core::config::{
    Config, Passthrough, ProviderEntry, SecretRef, SecretSource, Strategy,
};
use speakmux_core::outbound::{Clients, OutboundError};
use speakmux_core::routing::chain::{Provider, Providers};
use speakmux_core::speech::ProviderContext;

use crate::pass_through::PassThrough;

use super::models::known;
use super::{Built, Ready, RegistryError, RegistryErrorKind, RegistryErrors, native};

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
    clients: Clients,
    passing: BTreeMap<String, Arc<PassThrough>>,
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

    /// The HTTP clients the providers were built with: one for each way out
    /// of the configuration.
    #[must_use]
    pub fn clients(&self) -> &Clients {
        &self.clients
    }

    /// The provider's own API for each entry that has pass-through on, by the
    /// name of the entry.
    #[must_use]
    pub fn passing(&self) -> &BTreeMap<String, Arc<PassThrough>> {
        &self.passing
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
    /// against them before it calls a target, whether the entry's lists
    /// name the model or not. A model the manifest does not list, and every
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
/// provider entry, and one for an entry that runs on this computer. Each credential reference is resolved through `env`,
/// here and nowhere else. Providers whose calls leave the same way share an
/// HTTP client ([`Clients`]).
///
/// # Errors
///
/// Returns every problem of every entry, not only the first: an entry whose
/// `kind` no adapter has, an entry with a `base_url` its kind does not take
/// or without one its kind needs, an adapter that cannot be built, and each
/// credential whose variable is unset or empty
/// ([`RegistryErrorKind::SecretNotSet`]; the message names the variable).
/// Each of these names its entry. When an HTTP client cannot be built, or
/// a proxy's user name or password is not set, only that is reported, and it
/// names no entry. No message holds a secret.
pub fn targets(config: &Config, env: &dyn SecretSource) -> Result<Targets, RegistryErrors> {
    let clients = Clients::build(config, env)
        .map_err(|errors| RegistryErrors::new(errors.iter().map(not_built).collect()))?;
    let mut errors = Vec::new();
    let entries = config
        .providers
        .iter()
        .map(|(name, entry)| {
            let client = |key: &SecretRef| clients.get(config.route_of(name, key)).cloned();
            let built = entry_targets(entry, env, &client, &mut |error: RegistryError| {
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
    let passing = config
        .providers
        .iter()
        .filter(|(_, entry)| entry.passthrough != Passthrough::Off)
        .filter_map(|(name, entry)| {
            let found = passing(config, name, entry, env, &clients)
                .map_err(|error| errors.push(error.about(name)))
                .ok()??;
            Some((name.clone(), Arc::new(found)))
        })
        .collect();
    if errors.is_empty() {
        Ok(Targets {
            entries,
            clients,
            passing,
        })
    } else {
        Err(RegistryErrors::new(errors))
    }
}

/// The provider's own API as the entry `name` reaches it, with every key of
/// the entry that is set; one that is not is reported with the providers.
fn passing(
    config: &Config,
    name: &str,
    entry: &ProviderEntry,
    env: &dyn SecretSource,
    clients: &Clients,
) -> Result<Option<PassThrough>, RegistryError> {
    let Some(native) = native(&entry.kind) else {
        return Ok(None);
    };
    let keys = entry
        .credentials
        .iter()
        .filter_map(|key| {
            let client = clients.get_passing(config.route_of(name, key))?;
            Some((client.clone(), key.resolve(env).ok()?))
        })
        .collect();
    PassThrough::new(
        native,
        entry.base_url.as_ref(),
        entry.passthrough,
        entry.strategy,
        keys,
    )
    .map_err(|error| {
        RegistryError::new(
            RegistryErrorKind::Adapter,
            format!("pass-through could not be set up: {error}"),
        )
    })
}

/// A client that could not be built, as an error of the registry.
fn not_built(error: &OutboundError) -> RegistryError {
    let kind = match error {
        OutboundError::SecretNotSet { .. } => RegistryErrorKind::SecretNotSet,
        OutboundError::Client(_) => RegistryErrorKind::HttpClient,
    };
    RegistryError::new(kind, error.to_string())
}

/// The providers of one entry, each with the client `client` gives for its
/// key. Each problem goes to `report`; the list is
/// complete when nothing was reported.
fn entry_targets(
    entry: &ProviderEntry,
    env: &dyn SecretSource,
    client: &dyn Fn(&SecretRef) -> Option<reqwest::Client>,
    report: &mut dyn FnMut(RegistryError),
) -> Vec<Built> {
    let ready = Ready::check(&entry.kind, entry.base_url.as_ref())
        .map_err(&mut *report)
        .ok();
    if entry.is_local() {
        return vec![Built::on_this_computer()];
    }
    let mut built = Vec::new();
    for (index, reference) in entry.credentials.iter().enumerate() {
        let Ok(credential) = reference.resolve(env) else {
            report(RegistryError::new(
                RegistryErrorKind::SecretNotSet,
                format!(
                    "credential {} of the entry: {}",
                    index + 1,
                    reference.missing()
                ),
            ));
            continue;
        };
        let Some(ready) = &ready else { continue };
        // `load` refuses a name no proxy has, so this is for a configuration
        // that was built in code.
        let Some(http) = client(reference) else {
            report(RegistryError::new(
                RegistryErrorKind::HttpClient,
                format!(
                    "credential {} of the entry names an unknown proxy",
                    index + 1
                ),
            ));
            continue;
        };
        match ready.build(ProviderContext::new(http, credential)) {
            Ok(provider) => built.push(provider),
            Err(error) => report(error),
        }
    }
    built
}
