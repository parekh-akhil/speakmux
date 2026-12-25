//! Each kind's manifest, and the models a provider entry may serve directly.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use speakmux_core::config::{ChainKind, Config, ProviderEntry, is_shown_model};
use speakmux_core::manifest::{self, Date, Manifest, Price};
use speakmux_core::routing::chain::ModelInfo;
use speakmux_core::routing::limits::Limits;
use speakmux_core::speech::OfferedModel;

use super::{RegistryError, RegistryErrorKind, RegistryErrors, TABLE, sides, unknown_kind};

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

/// The kinds whose list of models is the same for every key: the list shows
/// that a model exists, not that the key may use it.
const SAME_LIST_FOR_EVERY_KEY: &[&str] = &["gemini"];

/// Whether the list of models a test of a key of `kind` reads is the key's
/// own, so a model missing from it is one the key may not use. `false` for
/// Gemini, which gives every key the same list, and for an unknown kind.
#[must_use]
pub fn lists_per_key(kind: &str) -> bool {
    manifest(kind).is_some() && !SAME_LIST_FOR_EVERY_KEY.contains(&kind)
}

/// The models of `offered`, the list a test of a key of `kind` read, that
/// an entry of the kind may serve.
///
/// For a kind whose manifest lists its models (`deepgram`, `gemini`,
/// `groq`), these are the manifest's models that `offered` names, in the
/// manifest's order, each with the manifest's side and the voices `offered`
/// lists under it; a model `offered` gives a side must have it there too.
/// A model the provider offers that the manifest does not list, such as a
/// chat model, is left out, because an entry may not serve it. For a kind
/// whose manifest lists none of its own (`openai_compatible`), every model
/// of `offered`, as it is.
#[must_use]
pub fn usable_models(kind: &str, offered: &[OfferedModel]) -> Vec<OfferedModel> {
    let Some(listed) = manifest(kind) else {
        return Vec::new();
    };
    if lists_no_models(listed) {
        return offered.to_vec();
    }
    listed
        .models
        .iter()
        .filter(|model| model.id != CONFIGURED_BY_USER)
        .filter_map(|model| {
            let side = match model.kind {
                manifest::Kind::Stt => ChainKind::Stt,
                manifest::Kind::Tts => ChainKind::Tts,
            };
            let matching: Vec<&OfferedModel> = offered
                .iter()
                .filter(|found| found.id == model.id && found.side.is_none_or(|s| s == side))
                .collect();
            if matching.is_empty() {
                return None;
            }
            let mut usable = OfferedModel::on(model.id.clone(), side);
            usable.voices = matching
                .iter()
                .flat_map(|found| found.voices.iter().cloned())
                .collect();
            usable.voices.sort();
            usable.voices.dedup();
            Some(usable)
        })
        .collect()
}

/// Every model the manifest of `kind` lists by its own id, with its side,
/// in the manifest's order. Empty for an unknown kind and for a kind that
/// lists none of its own (`openai_compatible`).
#[must_use]
pub fn known_models(kind: &str) -> Vec<(String, ChainKind)> {
    known(kind)
        .into_iter()
        .map(|model| (model.id, model.kind))
        .collect()
}

/// The published price of `model` on `side` in the manifest of `kind` that
/// is in force on `day`, in UTC ([`manifest::Model::price_on`]), when it
/// lists one.
#[must_use]
pub fn price(kind: &str, side: ChainKind, model: &str, day: Date) -> Option<&'static Price> {
    let wanted = match side {
        ChainKind::Stt => manifest::Kind::Stt,
        ChainKind::Tts => manifest::Kind::Tts,
    };
    manifest(kind)?
        .models
        .iter()
        .find(|listed| listed.kind == wanted && listed.id == model)?
        .price_on(day)
}

/// The published price of a live transcription with `model` in the manifest
/// of `kind` that is in force on `day`, in UTC, for a session that
/// `names_language` or not ([`manifest::Model::live_price_on`]).
#[must_use]
pub fn live_price(
    kind: &str,
    model: &str,
    day: Date,
    names_language: bool,
) -> Option<&'static Price> {
    manifest(kind)?
        .models
        .iter()
        .find(|listed| listed.kind == manifest::Kind::Stt && listed.id == model)?
        .live_price_on(day, names_language)
}

/// Whether the adapter of `kind` gives each call an id and reads what the
/// provider billed for it ([`SttProvider::billed_cost`](speakmux_core::speech::SttProvider::billed_cost)):
/// `deepgram` only.
#[must_use]
pub fn bills_per_call(kind: &str) -> bool {
    kind == "deepgram"
}

/// The models `entry` may serve directly, each with the side it serves and
/// its limits: first those of speech to text, then those of text to speech.
/// Each side is stated, never assumed:
///
/// - A kind whose manifest lists its models (such as `groq`) serves those,
///   with the limits the manifest gives each. When the entry writes the list
///   of a side (`stt_models` or `tts_models`), it serves on that side only
///   the models named there, in that order, and each must be one the
///   manifest lists for that side; without the list it serves every model
///   the manifest lists for the side, in the manifest's order.
/// - A kind whose manifest lists no models of its own, only the
///   `configured-by-user` placeholder (`openai_compatible`), serves on each
///   side the models the list of that side names, and none on a side whose
///   list is absent. They have no limits ([`Limits::default`]).
///
/// A model that serves two sides comes once per side.
///
/// # Errors
///
/// Returns [`RegistryErrorKind::UnknownKind`] when no adapter has the
/// entry's kind, [`RegistryErrorKind::Manifest`] when the kind's manifest
/// does not parse, and one [`RegistryErrorKind::UnknownModel`] for each
/// model of a list that the manifest does not list for that side, with the
/// side and the place in the list ([`RegistryError::model`]). A message
/// repeats a model only when it may be shown ([`is_shown_model`]). No error
/// names the entry.
pub fn models(entry: &ProviderEntry) -> Result<Vec<ModelInfo>, RegistryErrors> {
    let one = |error| RegistryErrors::new(vec![error]);
    sides(&entry.kind).ok_or_else(|| one(unknown_kind(&entry.kind)))?;
    let listed = manifest(&entry.kind).ok_or_else(|| {
        one(RegistryError::new(
            RegistryErrorKind::Manifest,
            format!("the manifest of kind `{}` could not be read", entry.kind),
        ))
    })?;
    if lists_no_models(listed) {
        Ok(configured(entry))
    } else {
        chosen(entry, listed)
    }
}

/// The models every provider entry of `config` may serve directly
/// ([`models`]), by the name of the entry: what
/// [`build_direct`](speakmux_core::routing::chain::build_direct) and
/// [`Providers::load_voices`](speakmux_core::routing::chain::Providers::load_voices)
/// take.
///
/// # Errors
///
/// Returns every error of [`models`] for every entry, in the order of the
/// entry names, each naming its entry.
pub fn direct_models(config: &Config) -> Result<BTreeMap<String, Vec<ModelInfo>>, RegistryErrors> {
    let mut found = BTreeMap::new();
    let mut errors = Vec::new();
    for (name, entry) in &config.providers {
        match models(entry) {
            Ok(served) => {
                found.insert(name.clone(), served);
            }
            Err(refused) => errors.extend(refused.into_iter().map(|error| error.about(name))),
        }
    }
    if errors.is_empty() {
        Ok(found)
    } else {
        Err(RegistryErrors::new(errors))
    }
}

/// Every model the manifest of `kind` lists by its own id, with its side
/// and limits: the models whose limits are known for an entry of the kind,
/// whatever its lists choose. Empty for an unknown kind and for a kind that
/// lists none of its own (`openai_compatible`).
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

/// Whether the manifest of `kind` lists `model` for the side `side`. `None`
/// when that says nothing of the model: no adapter has the kind, or its
/// manifest lists no models of its own (`openai_compatible`).
///
/// A target of a chain may name a model the manifest does not list: the
/// provider may have it all the same. It has no limits then.
#[must_use]
pub fn lists(kind: &str, side: ChainKind, model: &str) -> Option<bool> {
    let known = known(kind);
    let listed = || {
        let same = |listed: &ModelInfo| listed.kind == side && listed.id == model;
        known.iter().any(same)
    };
    (!known.is_empty()).then(listed)
}

/// Whether `manifest` lists no models of its own.
fn lists_no_models(manifest: &Manifest) -> bool {
    manifest
        .models
        .iter()
        .all(|model| model.id == CONFIGURED_BY_USER)
}

/// The models of an entry whose kind lists none: on each side, the models
/// of the entry's list for it, without limits.
fn configured(entry: &ProviderEntry) -> Vec<ModelInfo> {
    ChainKind::ALL
        .into_iter()
        .flat_map(|side| {
            let named = entry.models(side).unwrap_or_default();
            named.iter().map(move |id| ModelInfo {
                id: id.clone(),
                kind: side,
                limits: Limits::default(),
            })
        })
        .collect()
}

/// The manifest's models that the entry serves, side by side: those its
/// list of a side names, in the order of the list, or every model of the
/// side without a list; or an error for each name the manifest does not
/// list for the side.
fn chosen(entry: &ProviderEntry, listed: &Manifest) -> Result<Vec<ModelInfo>, RegistryErrors> {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for side in ChainKind::ALL {
        let of_side: Vec<ModelInfo> = listed
            .models
            .iter()
            .map(ModelInfo::from)
            .filter(|model| model.kind == side)
            .collect();
        let Some(names) = entry.models(side) else {
            found.extend(of_side);
            continue;
        };
        for (place, name) in names.iter().enumerate() {
            match of_side.iter().find(|model| model.id == *name) {
                Some(model) => found.push(model.clone()),
                None => {
                    let error = not_listed(name, side, &entry.kind, &of_side);
                    errors.push(error.at_model(side, place));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(found)
    } else {
        Err(RegistryErrors::new(errors))
    }
}

/// The error of a model `name` of the list of `side` that the manifest of
/// `kind` does not list for that side; `of_side` holds those it lists.
fn not_listed(name: &str, side: ChainKind, kind: &str, of_side: &[ModelInfo]) -> RegistryError {
    let (list, words) = match side {
        ChainKind::Stt => ("stt_models", "speech-to-text"),
        ChainKind::Tts => ("tts_models", "text-to-speech"),
    };
    let model = if is_shown_model(name) {
        format!("model `{name}` in `{list}`")
    } else {
        format!("a model in `{list}`, which is not shown because it may be a secret,")
    };
    let known: Vec<String> = of_side
        .iter()
        .map(|model| format!("`{}`", model.id))
        .collect();
    let lists = if known.is_empty() {
        format!("it lists no {words} model")
    } else {
        format!("its {words} models are {}", known.join(", "))
    };
    RegistryError::new(
        RegistryErrorKind::UnknownModel,
        format!("{model} is not a {words} model the manifest of kind `{kind}` lists; {lists}"),
    )
}
