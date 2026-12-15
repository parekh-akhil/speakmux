//! Each kind's manifest, and the models a provider entry may serve directly.

use std::sync::LazyLock;

use speakmux_core::config::{ChainKind, ProviderEntry};
use speakmux_core::manifest::{self, Manifest};
use speakmux_core::routing::chain::ModelInfo;
use speakmux_core::routing::limits::Limits;

use super::{RegistryError, RegistryErrorKind, RegistryErrors, Sides, TABLE, sides, unknown_kind};

/// The id a manifest gives its models when the models are whatever the
/// user's server offers: the kind lists no models of its own.
const CONFIGURED_BY_USER: &str = "configured-by-user";

/// The manifest of each kind of [`TABLE`], at the same place, parsed once.
/// `None` for a text that does not parse, which a test rules out.
static MANIFESTS: LazyLock<Vec<Option<Manifest>>> = LazyLock::new(|| {
    TABLE
        .iter()
        .map(|kind| manifest::parse(kind.manifest).ok())
        .collect()
});

/// The manifest of `kind`: its `provider.toml`, built into the program and
/// parsed the first time it is asked for. `None` when no adapter has that
/// kind, or when its manifest does not parse, which a test of every kind
/// rules out.
#[must_use]
pub fn manifest(kind: &str) -> Option<&'static Manifest> {
    let place = TABLE.iter().position(|known| known.name == kind)?;
    MANIFESTS.get(place)?.as_ref()
}

/// The models `entry` may serve directly, each with the side it serves and
/// its limits.
///
/// - A kind whose manifest lists its models (such as `groq`) serves those,
///   with the limits the manifest gives each. When the entry writes
///   `models`, it serves only the models named there, in that order; each
///   must be one the manifest lists.
/// - A kind whose manifest lists no models of its own, only the
///   `configured-by-user` placeholder (`openai_compatible`), serves the
///   models the entry's `models` names, and none without it. Which side
///   such a model serves cannot be known from a manifest, so each is served
///   on every side the kind serves ([`sides`]), and it has no limits
///   ([`Limits::default`]).
///
/// A model that serves two sides comes once per side.
///
/// # Errors
///
/// Returns [`RegistryErrorKind::UnknownKind`] when no adapter has the
/// entry's kind, [`RegistryErrorKind::Manifest`] when the kind's manifest
/// does not parse, and one [`RegistryErrorKind::UnknownModel`] for each
/// model of `models` that the manifest does not list, with its place in the
/// list ([`RegistryError::model`]). No error names the entry.
pub fn models(entry: &ProviderEntry) -> Result<Vec<ModelInfo>, RegistryErrors> {
    let one = |error| RegistryErrors::new(vec![error]);
    let served = sides(&entry.kind).ok_or_else(|| one(unknown_kind(&entry.kind)))?;
    let listed = manifest(&entry.kind).ok_or_else(|| {
        one(RegistryError::new(
            RegistryErrorKind::Manifest,
            format!("the manifest of kind `{}` could not be read", entry.kind),
        ))
    })?;
    if lists_no_models(listed) {
        Ok(configured(entry, served))
    } else if entry.models.is_empty() {
        Ok(listed.models.iter().map(ModelInfo::from).collect())
    } else {
        restricted(entry, listed)
    }
}

/// Every model the manifest of `kind` lists by its own id, with its side
/// and limits: the models whose limits are known for an entry of the kind,
/// whatever its `models` chooses. Empty for an unknown kind and for a kind
/// that lists none of its own (`openai_compatible`).
pub(super) fn known(kind: &str) -> Vec<ModelInfo> {
    manifest(kind).map_or_else(Vec::new, |listed| {
        listed
            .models
            .iter()
            .filter(|model| model.id != CONFIGURED_BY_USER)
            .map(ModelInfo::from)
            .collect()
    })
}

/// Whether `manifest` lists no models of its own.
fn lists_no_models(manifest: &Manifest) -> bool {
    manifest
        .models
        .iter()
        .all(|model| model.id == CONFIGURED_BY_USER)
}

/// The models of an entry whose kind lists none: each of its `models`, on
/// each side the kind serves, without limits.
fn configured(entry: &ProviderEntry, served: Sides) -> Vec<ModelInfo> {
    let kinds: Vec<ChainKind> = ChainKind::ALL
        .into_iter()
        .filter(|kind| served.serves(*kind))
        .collect();
    entry
        .models
        .iter()
        .flat_map(|id| {
            kinds.iter().map(move |kind| ModelInfo {
                id: id.clone(),
                kind: *kind,
                limits: Limits::default(),
            })
        })
        .collect()
}

/// The manifest's models that the entry's `models` names, in the order of
/// `models`, or an error for each name the manifest does not list.
fn restricted(entry: &ProviderEntry, listed: &Manifest) -> Result<Vec<ModelInfo>, RegistryErrors> {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for (place, name) in entry.models.iter().enumerate() {
        let matching: Vec<ModelInfo> = listed
            .models
            .iter()
            .filter(|model| model.id == *name)
            .map(ModelInfo::from)
            .collect();
        if matching.is_empty() {
            errors.push(not_listed(name, &entry.kind, listed).at_model(place));
        }
        found.extend(matching);
    }
    if errors.is_empty() {
        Ok(found)
    } else {
        Err(RegistryErrors::new(errors))
    }
}

/// The error of a model that the manifest of `kind` does not list.
fn not_listed(name: &str, kind: &str, listed: &Manifest) -> RegistryError {
    let mut known: Vec<String> = listed
        .models
        .iter()
        .map(|model| format!("`{}`", model.id))
        .collect();
    known.dedup();
    RegistryError::new(
        RegistryErrorKind::UnknownModel,
        format!(
            "model `{name}` in `models` is not one the manifest of kind `{kind}` lists; it lists {}",
            known.join(", ")
        ),
    )
}
