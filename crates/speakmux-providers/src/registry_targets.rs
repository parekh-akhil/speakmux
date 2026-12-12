//! Every provider a configuration asks for.

use std::collections::BTreeMap;

use speakmux_core::config::{Config, ProviderEntry, SecretSource};
use speakmux_core::speech::{ProviderContext, http_client};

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
    entries: BTreeMap<String, Vec<Built>>,
}

impl Targets {
    /// The providers of the entry named `entry`, at the index of their
    /// credential. `None` when the configuration has no such entry.
    #[must_use]
    pub fn get(&self, entry: &str) -> Option<&[Built]> {
        self.entries.get(entry).map(Vec::as_slice)
    }

    /// Every entry with its providers, in the order of the entry names.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &[Built])> {
        self.entries
            .iter()
            .map(|(name, built)| (name.as_str(), built.as_slice()))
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
            (name.clone(), built)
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
