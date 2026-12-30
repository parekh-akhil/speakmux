//! What the web page shows of the running gateway: its state and what is
//! left to set up, its services, its routes, the health of their targets,
//! and the problems of its configuration file as it is now.
//!
//! Nothing here holds a secret: a key is named by its variable, and a model
//! that may be a key written in the wrong place is not shown.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axum::extract::State;
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use speakmux_core::config::{
    ChainKind, Config, Origin, Passthrough, ProcessEnv, SecretRef, SecretSource, SecretsFile,
    TargetRef, WithSecrets, last_four,
};
use speakmux_core::manifest::{Kind as ManifestKind, Manifest, Status as CapabilityStatus};
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::health::{Cause, State as TargetState};
use speakmux_providers::check::{self, shown};
use speakmux_store::KeyNote;
use tokio::time::Instant;
use utoipa::ToSchema;

use super::AdminError;
use super::config::files_of;
use super::proxy_settings::name_of;
use super::session::blocking;
use crate::app::AppState;
use crate::live::Live;
use crate::models::unix_now;

/// The state of the gateway and what is left to set up.
#[derive(Debug, Serialize, ToSchema)]
pub struct Status {
    /// The version of speakmux.
    pub version: &'static str,
    /// When the gateway started, in seconds since 1970.
    pub started_at: u64,
    /// The address the gateway listens on, as `listen` writes it.
    pub listen: String,
    /// Whether a request to the public API needs a gateway key.
    pub authentication: bool,
    /// How many keys apps may use while authentication is on: the keys of
    /// `[server.auth]` and the access keys that are on. 0 while it is off.
    pub gateway_keys: usize,
    /// How many services (provider entries) are configured.
    pub services: usize,
    /// How many routes (chains) are configured.
    pub routes: usize,
    /// The steps of setting the gateway up, in order, each done or not.
    pub checklist: Vec<ChecklistStep>,
}

/// One step of setting the gateway up.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChecklistStep {
    /// Which step: `add_service`, `add_route` or `protect_gateway`.
    pub id: &'static str,
    /// Whether it is done.
    pub done: bool,
}

/// The state of the gateway and what is left to set up.
#[utoipa::path(
    get,
    path = "/status",
    tag = "gateway",
    responses((status = 200, description = "The state of the gateway", body = Status))
)]
pub(crate) async fn status(State(state): State<AppState>) -> Json<Status> {
    let config = state.config();
    let auth = &config.server.auth;
    let access = state.admin().map_or(0, |admin| admin.access_keys().count());
    let gateway_keys = if auth.enabled {
        auth.keys.len() + access
    } else {
        0
    };
    let protected = gateway_keys > 0;
    Json(Status {
        version: env!("CARGO_PKG_VERSION"),
        started_at: state.started(),
        listen: config.server.listen.to_string(),
        authentication: auth.enabled,
        gateway_keys,
        services: config.providers.len(),
        routes: config.chains.len(),
        checklist: vec![
            ChecklistStep {
                id: "add_service",
                done: !config.providers.is_empty(),
            },
            ChecklistStep {
                id: "add_route",
                done: !config.chains.is_empty(),
            },
            ChecklistStep {
                id: "protect_gateway",
                done: protected,
            },
        ],
    })
}

/// One service: a provider entry of the configuration.
#[derive(Debug, Serialize, ToSchema)]
pub struct Service {
    /// The name of the entry in the file.
    pub name: String,
    /// The name the page shows, when the file gives one.
    pub display_name: Option<String>,
    /// Which adapter serves it, such as `groq` or `openai_compatible`.
    pub kind: String,
    /// The address of its API, for a kind that takes one.
    pub base_url: Option<String>,
    /// The order its keys are tried in: `ordered`, `round_robin` or
    /// `latency`.
    pub strategy: &'static str,
    /// Its keys: those it uses, in the order they are tried, then those
    /// turned off on the page.
    pub keys: Vec<ServiceKey>,
    /// The models a request may name directly, as `name/model`.
    pub models: Vec<ServiceModel>,
    /// The proxy its calls go through, or `direct` for none. Null when the
    /// entry names none, so the gateway's own applies (`GET /proxies`).
    pub proxy: Option<String>,
    /// What an app with leave reaches of the provider's own API at
    /// `/passthrough/<name>/`.
    pub passthrough: Reach,
}

/// What an app reaches of a provider's own API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// Nothing.
    Off,
    /// Its speech endpoints and its list of models.
    Speech,
    /// Every address of it.
    All,
}

impl From<Passthrough> for Reach {
    fn from(passthrough: Passthrough) -> Self {
        match passthrough {
            Passthrough::Off => Self::Off,
            Passthrough::Speech => Self::Speech,
            Passthrough::All => Self::All,
        }
    }
}

impl From<Reach> for Passthrough {
    fn from(reach: Reach) -> Self {
        match reach {
            Reach::Off => Self::Off,
            Reach::Speech => Self::Speech,
            Reach::All => Self::All,
        }
    }
}

/// A key of a service. Never the key itself.
#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceKey {
    /// How the configuration names it: `env:NAME` or `secret:NAME`.
    pub key: String,
    /// The name of its environment variable or of its key in the secrets
    /// file.
    pub name: String,
    /// `env` for an environment variable, `secret` for the secrets file.
    pub source: &'static str,
    /// Whether the service uses it. A key turned off on the page is listed
    /// until it is removed from the secrets file.
    pub on: bool,
    /// Whether the gateway has its value.
    pub set: bool,
    /// Its last four characters, for a key of at least 12.
    pub last_four: Option<String>,
    /// When it was added on the page, in seconds since 1970.
    pub added_at: Option<u64>,
    /// Its last test.
    pub test: Option<KeyTestNote>,
    /// The models its last test listed, when that test read a list.
    pub models: Option<KeyModels>,
    /// Whether the service let it read what it billed, the last time the
    /// gateway asked: `true` when it did, `false` when it refused, so the
    /// requests it makes keep their estimates; `null` when it was never
    /// asked.
    pub reads_billing: Option<bool>,
    /// The proxy its calls go through, or `direct` for none, when the
    /// service names one for this key alone.
    pub proxy: Option<String>,
}

/// The models a test of a key listed.
#[derive(Debug, Serialize, ToSchema)]
pub struct KeyModels {
    /// When the list was read, in seconds since 1970.
    pub read_at: u64,
    /// Whether the list is the key's own, so a model missing from it is one
    /// the key may not use. `false` for a kind that gives every key the
    /// same list (Gemini): it shows that a model exists, not that the key
    /// still has quota for it.
    pub per_key: bool,
    /// The models, in the order of the kind's list. For a kind that lists
    /// its models (`deepgram`, `gemini`, `groq`), only those an entry may
    /// serve.
    pub models: Vec<KeyModel>,
}

/// One model a key may use.
#[derive(Debug, Serialize, ToSchema)]
pub struct KeyModel {
    /// The model.
    pub id: String,
    /// `stt` or `tts`; none when the list did not say (`openai_compatible`).
    pub side: Option<String>,
    /// The voices listed under it, when its service lists voices as models
    /// of their own (Deepgram's text to speech); else empty.
    pub voices: Vec<String>,
}

impl KeyModels {
    /// What the page shows of `models`, read for a key of `kind`.
    pub(crate) fn of(kind: &str, models: &speakmux_store::KeyModels) -> Self {
        Self {
            read_at: models.read_at,
            per_key: speakmux_providers::registry::lists_per_key(kind),
            models: models
                .models
                .iter()
                .map(|model| KeyModel {
                    id: model.id.clone(),
                    side: model.side.clone(),
                    voices: model.voices.clone(),
                })
                .collect(),
        }
    }
}

/// The last test of a key.
#[derive(Debug, Serialize, ToSchema)]
pub struct KeyTestNote {
    /// `works`, `rejected`, `unknown` or `not_offered`.
    pub result: &'static str,
    /// The provider's message, which holds no key.
    pub message: Option<String>,
    /// When, in seconds since 1970.
    pub tested_at: u64,
}

/// A model a service serves directly.
#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceModel {
    /// The model, or a note in its place when it may be a secret.
    pub id: String,
    /// `stt` for speech to text, `tts` for text to speech.
    pub side: &'static str,
    /// The speech formats it can answer in, such as `wav` and `mp3`.
    /// Empty when its service lists none, so any may be asked for, and for
    /// speech to text.
    pub formats: Vec<String>,
    /// Whether it gives a transcription's timed segments: false for a
    /// speech-to-text model whose service says it gives none, and for text
    /// to speech.
    pub segments: bool,
    /// Whether it gives the time of each word of a transcription: false for
    /// a speech-to-text model whose service says it gives none, and for
    /// text to speech.
    pub words: bool,
    /// Whether it transcribes a finished clip: false for a speech-to-text
    /// model that only transcribes live audio, and for text to speech.
    pub clips: bool,
    /// Whether it transcribes speech while it is spoken, over a WebSocket.
    /// False for text to speech.
    pub live: bool,
    /// Whether it sends its speech while it makes it, by its service's
    /// manifest. The speech of any other text-to-speech model can be
    /// streamed too, in finished pieces.
    pub streams: bool,
}

/// The services of the configuration.
#[utoipa::path(
    get,
    path = "/services",
    tag = "gateway",
    responses((status = 200, description = "Every service, in the order of their names, with its keys", body = [Service]))
)]
pub(crate) async fn services(
    State(state): State<AppState>,
    live: Option<Extension<Arc<Live>>>,
) -> Result<Json<Vec<Service>>, AdminError> {
    let live = live.map(|Extension(live)| live);
    let secrets = match files_of(&state, live.as_ref()) {
        Some(files) => tokio::task::spawn_blocking(move || files.secrets().unwrap_or_default())
            .await
            .map_err(|_| AdminError::Store)?,
        None => SecretsFile::default(),
    };
    let notes = match state.admin() {
        Some(admin) => blocking(admin, |store| store.keys()).await?,
        None => Vec::new(),
    };
    let env: &(dyn SecretSource + Send + Sync) = match &live {
        Some(live) => live.env(),
        None => &ProcessEnv,
    };
    let source = WithSecrets {
        env,
        secrets: &secrets,
    };
    let config = state.config();
    let services = config
        .providers
        .iter()
        .map(|(name, entry)| {
            let prefix = format!("{name}/");
            let models = state
                .directs()
                .filter_map(|(id, direct)| Some((id.strip_prefix(&prefix)?, direct)))
                .flat_map(|(model, direct)| {
                    ChainKind::ALL
                        .into_iter()
                        .filter(|kind| direct.get(*kind).is_some())
                        .filter_map(move |kind| {
                            Some(ServiceModel {
                                id: shown(model).to_owned(),
                                side: kind.name(),
                                formats: formats(direct.get(kind)?),
                                segments: kind == ChainKind::Stt
                                    && gives_segments(&entry.kind, model),
                                words: kind == ChainKind::Stt && gives_words(&entry.kind, model),
                                clips: kind == ChainKind::Stt && takes_clips(&entry.kind, model),
                                live: direct.get(kind).is_some_and(Chain::hears_live),
                                streams: kind == ChainKind::Tts
                                    && speakmux_providers::registry::manifest(&entry.kind)
                                        .is_some_and(|manifest| streams_speech(manifest, model)),
                            })
                        })
                })
                .collect();
            let off = notes
                .iter()
                .filter(|note| note.service.as_deref() == Some(name.as_str()))
                .filter_map(|note| SecretRef::parse(&note.reference))
                .filter(|key| !entry.credentials.contains(key) && key.is_set(&source));
            let keys = entry
                .credentials
                .iter()
                .map(|key| (key.clone(), true))
                .chain(off.map(|key| (key, false)))
                .map(|(key, on)| ServiceKey {
                    proxy: entry.key_proxies.get(&key).map(name_of),
                    ..service_key(&entry.kind, &key, on, &source, &notes)
                })
                .collect();
            Service {
                name: name.clone(),
                display_name: entry.display_name.clone(),
                kind: entry.kind.clone(),
                base_url: entry.base_url.as_ref().map(ToString::to_string),
                strategy: entry.strategy.name(),
                keys,
                models,
                proxy: entry.proxy.as_ref().map(name_of),
                passthrough: entry.passthrough.into(),
            }
        })
        .collect();
    Ok(Json(services))
}

/// What the page shows of `key`.
fn service_key(
    kind: &str,
    key: &SecretRef,
    on: bool,
    source: &WithSecrets<'_>,
    notes: &[KeyNote],
) -> ServiceKey {
    let reference = key.to_string();
    let note = notes.iter().find(|note| note.reference == reference);
    let value = key.resolve(source).ok();
    ServiceKey {
        name: key.name().to_owned(),
        source: match key.origin() {
            Origin::Env => "env",
            Origin::SecretsFile => "secret",
        },
        on,
        set: value.is_some(),
        last_four: value.and_then(|value| last_four(value.expose())),
        added_at: note.and_then(|note| note.added_at),
        test: note
            .and_then(|note| note.tested.clone())
            .map(|(tested_at, test, message)| KeyTestNote {
                result: test.name(),
                message,
                tested_at,
            }),
        models: note
            .and_then(|note| note.models.as_ref())
            .map(|models| KeyModels::of(kind, models)),
        reads_billing: note.and_then(|note| note.reads_billing),
        proxy: None,
        key: reference,
    }
}

/// One route: a chain of the configuration.
#[derive(Debug, Serialize, ToSchema)]
pub struct Route {
    /// The name of the chain, which requests name as their model.
    pub name: String,
    /// The name the page shows, when the file gives one.
    pub display_name: Option<String>,
    /// `stt` for speech to text, `tts` for text to speech.
    pub kind: &'static str,
    /// The time one request may take over all steps, in milliseconds.
    pub deadline_ms: u64,
    /// The steps in the order they run.
    pub steps: Vec<RouteStep>,
    /// Whether a failed target is called again.
    pub retry: bool,
    /// Whether the route moves on to the next target after a failure.
    pub fallback: bool,
    /// Whether a target that keeps failing rests for a while.
    pub health: bool,
    /// The voice used when a request names none: an alias or a service's
    /// own voice. Speech routes only.
    pub default_voice: Option<String>,
    /// The language used when a request names none and none is found in its
    /// text. Speech routes only.
    pub default_language: Option<String>,
    /// The route that runs a request in each language, by language code.
    /// Changed in the file only.
    pub languages: BTreeMap<String, String>,
    /// The speech formats it can answer in, such as `wav` and `mp3`: those
    /// of its services together. Empty when a service of it lists none, so
    /// any may be asked for, and for speech to text.
    pub formats: Vec<String>,
    /// Whether every service of a speech-to-text route gives a
    /// transcription's timed segments. False for text to speech.
    pub segments: bool,
    /// Which services of a speech-to-text route give the time of each word.
    /// `none` for text to speech.
    pub words: Share,
    /// Whether a service of a speech-to-text route transcribes a finished
    /// clip. False for text to speech.
    pub clips: bool,
    /// Whether a service of a speech-to-text route transcribes speech while
    /// it is spoken. False for text to speech.
    pub live: bool,
}

/// How many services of a route can do something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Share {
    /// Every one, so it can be asked for whichever answers.
    All,
    /// Some: a request for it passes over the others.
    Some,
    /// None, so a request for it is refused.
    None,
}

impl Share {
    /// The share of `answers` that are yes. `None` when there is no answer.
    fn of(answers: impl IntoIterator<Item = bool>) -> Self {
        let (mut yes, mut no) = (false, false);
        for answer in answers {
            yes |= answer;
            no |= !answer;
        }
        match (yes, no) {
            (true, false) => Self::All,
            (true, true) => Self::Some,
            (false, _) => Self::None,
        }
    }
}

/// One step of a route.
#[derive(Debug, Serialize, ToSchema)]
pub struct RouteStep {
    /// The order its targets are tried in.
    pub strategy: &'static str,
    /// The time the step may take, in milliseconds.
    pub deadline_ms: u64,
    /// Its targets, each `service/model`.
    pub targets: Vec<String>,
}

/// The routes of the configuration.
#[utoipa::path(
    get,
    path = "/routes",
    tag = "gateway",
    responses((status = 200, description = "Every route, in the order of their names", body = [Route]))
)]
pub(crate) async fn routes(State(state): State<AppState>) -> Json<Vec<Route>> {
    let config = state.config();
    let routes = config
        .chains
        .iter()
        .filter_map(|(name, chain)| {
            let effective = config.effective(name)?;
            // What each target of a speech-to-text route answers to `asked`.
            let heard = |asked: fn(&str, &str) -> bool| {
                chain
                    .steps
                    .iter()
                    .filter(|_| chain.kind == ChainKind::Stt)
                    .flat_map(|step| &step.targets)
                    .map(move |target| {
                        config
                            .providers
                            .get(&target.provider)
                            .is_some_and(|entry| asked(&entry.kind, &target.model))
                    })
            };
            Some(Route {
                name: name.clone(),
                display_name: chain.display_name.clone(),
                kind: chain.kind.name(),
                deadline_ms: chain.deadline_ms,
                steps: chain
                    .steps
                    .iter()
                    .map(|step| RouteStep {
                        strategy: step.strategy.name(),
                        deadline_ms: millis(step.deadline_or(chain)),
                        targets: step.targets.iter().map(target).collect(),
                    })
                    .collect(),
                retry: effective.retry.enabled,
                fallback: effective.fallback.enabled,
                health: effective.health.enabled,
                default_voice: chain.default_voice.clone(),
                default_language: chain.default_language.clone(),
                languages: chain
                    .languages
                    .iter()
                    .map(|(code, route)| (code.to_owned(), route.clone()))
                    .collect(),
                formats: state.chain(name).map(formats).unwrap_or_default(),
                segments: Share::of(heard(gives_segments)) == Share::All,
                words: Share::of(heard(gives_words)),
                clips: Share::of(heard(takes_clips)) != Share::None,
                live: state.chain(name).is_some_and(Chain::hears_live),
            })
        })
        .collect();
    Json(routes)
}

/// Whether the manifest of `kind` says `model`, or else the kind's speech
/// to text, gives timed segments: not when it marks `verbose` unsupported.
/// A kind or model the manifest does not list is taken to give them.
fn gives_segments(kind: &str, model: &str) -> bool {
    may_have(kind, model, "verbose")
}

/// Whether `model` of `kind` gives the time of each word, read as
/// [`gives_segments`] is: not when it marks `word_timestamps` unsupported.
fn gives_words(kind: &str, model: &str) -> bool {
    may_have(kind, model, "word_timestamps")
}

/// Whether `model` of `kind` transcribes a finished clip, read as
/// [`gives_segments`] is: not when it marks `sync` unsupported.
fn takes_clips(kind: &str, model: &str) -> bool {
    may_have(kind, model, "sync")
}

/// Whether the manifest of `kind` leaves it open that `model`, or else the
/// kind's speech to text, has the capability `name`.
fn may_have(kind: &str, model: &str, name: &str) -> bool {
    speakmux_providers::registry::manifest(kind).is_none_or(|manifest| {
        capability(manifest, ManifestKind::Stt, model, name) != Some(CapabilityStatus::Unsupported)
    })
}

/// Whether `manifest` says `model`, or else its text to speech, sends its
/// speech while it makes it: when it marks `stream` done or partly done.
fn streams_speech(manifest: &Manifest, model: &str) -> bool {
    matches!(
        capability(manifest, ManifestKind::Tts, model, "stream"),
        Some(CapabilityStatus::Done | CapabilityStatus::Partial)
    )
}

/// How well `manifest` says `model` supports a capability of `side`: its
/// own status when it has one, or else the side's.
fn capability(
    manifest: &Manifest,
    side: ManifestKind,
    model: &str,
    name: &str,
) -> Option<CapabilityStatus> {
    let of_model = manifest
        .models
        .iter()
        .find(|found| found.id == model && found.kind == side)
        .and_then(|found| found.capabilities.get(name));
    let section = match side {
        ManifestKind::Stt => &manifest.stt,
        ManifestKind::Tts => &manifest.tts,
    };
    let of_side = section
        .as_ref()
        .and_then(|section| section.capabilities.get(name));
    of_model.or(of_side).map(|found| found.status)
}

/// The speech formats of `chain`, as [`Chain::speech_formats`] gives them.
fn formats(chain: &Chain) -> Vec<String> {
    chain
        .speech_formats()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The health of the targets of every route.
#[derive(Debug, Serialize, ToSchema)]
pub struct Health {
    /// When this was read, in seconds since 1970.
    pub read_at: u64,
    /// Each route with its targets, the routes of the file first, then the
    /// `service/model` names a request may use directly that have a target
    /// resting.
    pub routes: Vec<RouteHealth>,
}

/// The health of the targets of one route.
#[derive(Debug, Serialize, ToSchema)]
pub struct RouteHealth {
    /// The route: a chain's name, or a `service/model` used directly.
    pub name: String,
    /// Whether it is a `service/model` used directly and not a chain.
    pub direct: bool,
    /// Its targets, one for each key of each written target.
    pub targets: Vec<TargetHealth>,
}

/// The health of one target: one key of one `service/model`.
#[derive(Debug, Serialize, ToSchema)]
pub struct TargetHealth {
    /// The service, as the file names it.
    pub service: String,
    /// The model, or a note in its place when it may be a secret.
    pub model: String,
    /// The variable of the key the target uses.
    pub key: String,
    /// `available`, or `resting` while it is skipped.
    pub state: &'static str,
    /// While resting: until when, in seconds since 1970.
    pub until: Option<u64>,
    /// While resting: why, `quota`, `rejected_key` or `failures`.
    pub cause: Option<&'static str>,
    /// Whether the last test of the key listed the model: `false` when it
    /// did not, so the key may not be able to use it. None when no test of
    /// the key read a list, and for a service that gives every key the same
    /// list (Gemini).
    pub model_offered: Option<bool>,
}

/// The health of the targets of every route, as the routes see it now.
#[utoipa::path(
    get,
    path = "/health",
    tag = "gateway",
    responses((status = 200, description = "The health of every target", body = Health))
)]
pub(crate) async fn health(State(state): State<AppState>) -> Json<Health> {
    let notes = key_notes(&state).await;
    let now = Instant::now();
    let wall = unix_now();
    let config = state.config();
    let seen = Seen {
        config,
        notes: &notes,
        now,
        wall,
    };
    let mut routes: Vec<RouteHealth> = state
        .chains()
        .map(|(name, chain)| route_health(name, false, chain, &seen))
        .collect();
    for (name, direct) in state.directs() {
        for kind in ChainKind::ALL {
            let Some(chain) = direct.get(kind) else {
                continue;
            };
            let found = route_health(name, true, chain, &seen);
            if found
                .targets
                .iter()
                .any(|target| target.state != "available")
            {
                routes.push(found);
            }
        }
    }
    Json(Health {
        read_at: wall,
        routes,
    })
}

/// What the store knows of every key; none when the gateway has no store
/// or it cannot be read, so nothing is flagged.
async fn key_notes(state: &AppState) -> Vec<KeyNote> {
    match state.admin() {
        Some(admin) => blocking(admin, speakmux_store::Store::keys)
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    }
}

/// Whether the last list of models of the key `reference`, of a service of
/// `kind`, has `model` on `side`: none when it says nothing, because no
/// test read a list or the kind gives every key the same list.
pub(crate) fn key_offers(
    kind: &str,
    notes: &[KeyNote],
    reference: &str,
    model: &str,
    side: ChainKind,
) -> Option<bool> {
    if !speakmux_providers::registry::lists_per_key(kind) {
        return None;
    }
    let listed = notes
        .iter()
        .find(|note| note.reference == reference)?
        .models
        .as_ref()?;
    Some(listed.models.iter().any(|offered| {
        offered.id == model
            && offered
                .side
                .as_deref()
                .is_none_or(|found| found == side.name())
    }))
}

/// What the health of a route is read against.
struct Seen<'a> {
    config: &'a Config,
    notes: &'a [KeyNote],
    now: Instant,
    wall: u64,
}

fn route_health(name: &str, direct: bool, chain: &Chain, seen: &Seen<'_>) -> RouteHealth {
    let Seen {
        config,
        notes,
        now,
        wall,
    } = *seen;
    let targets = chain
        .targets()
        .into_iter()
        .flatten()
        .map(|target| {
            let entry = config.providers.get(&target.provider);
            let credential = entry.and_then(|entry| entry.credentials.get(target.credential));
            let key = credential.map_or_else(String::new, |key| key.name().to_owned());
            let model_offered = entry.zip(credential).and_then(|(entry, credential)| {
                key_offers(
                    &entry.kind,
                    notes,
                    &credential.to_string(),
                    &target.model,
                    chain.kind(),
                )
            });
            let (state, until, cause) = match chain.state(&target, now) {
                TargetState::Available => ("available", None, None),
                TargetState::CoolingDown { until, cause } => {
                    let left = until.saturating_duration_since(now);
                    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
                    ("resting", Some(wall + seconds), Some(cause_name(cause)))
                }
            };
            TargetHealth {
                service: target.provider.clone(),
                model: shown(&target.model).to_owned(),
                key,
                state,
                until,
                cause,
                model_offered,
            }
        })
        .collect();
    RouteHealth {
        name: if direct {
            shown_direct(name)
        } else {
            name.to_owned()
        },
        direct,
        targets,
    }
}

/// The problems of the configuration file as it is now.
#[derive(Debug, Serialize, ToSchema)]
pub struct Problems {
    /// The file, as the gateway was started with it.
    pub file: String,
    /// Whether the file differs from the one the gateway runs with: Reload
    /// from file applies it.
    pub changed: bool,
    /// What is wrong, in file order. The gateway would not start with
    /// these.
    pub problems: Vec<ProblemItem>,
    /// What is valid and may still be a mistake.
    pub warnings: Vec<WarningItem>,
    /// The keys that the file names and the gateway does not have: the
    /// name of an environment variable, or `secret:NAME` for a key missing
    /// from the secrets file.
    pub unset: Vec<String>,
}

/// One problem of the file.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProblemItem {
    /// A stable name for what is wrong, such as `out_of_range` or
    /// `unreadable`.
    pub code: &'static str,
    /// What is wrong and what is allowed.
    pub message: String,
    /// The line it is on, from 1, when that is known.
    pub line: Option<usize>,
    /// The column it starts at, from 1, when that is known.
    pub column: Option<usize>,
}

/// One warning about the file.
#[derive(Debug, Serialize, ToSchema)]
pub struct WarningItem {
    /// A stable name for it, such as `unlisted_model`.
    pub code: &'static str,
    /// The route it is about.
    pub route: String,
    /// What may be wrong.
    pub message: String,
}

/// The problems of the configuration file as it is on disk now, as
/// `speakmux check-config` finds them.
#[utoipa::path(
    get,
    path = "/problems",
    tag = "gateway",
    responses((status = 200, description = "The problems of the configuration file", body = Problems))
)]
pub(crate) async fn problems(
    State(state): State<AppState>,
    live: Option<Extension<Arc<Live>>>,
) -> Result<Json<Problems>, AdminError> {
    let live = live.map(|Extension(live)| live);
    let notes = key_notes(&state).await;
    let secrets = match files_of(&state, live.as_ref()) {
        Some(files) => tokio::task::spawn_blocking(move || files.secrets())
            .await
            .map_err(|_| AdminError::Store)?,
        None => Ok(SecretsFile::default()),
    };
    let running = state.config_text().to_owned();
    let file = state.config_name().to_owned();
    let path = state.admin().and_then(|admin| admin.config_path().cloned());
    let text = match path {
        Some(path) => tokio::task::spawn_blocking(move || std::fs::read_to_string(path))
            .await
            .map_err(|_| AdminError::Store)?,
        None => Ok(running.clone()),
    };
    let text = match text {
        Ok(text) => text,
        Err(error) => {
            return Ok(Json(Problems {
                file,
                changed: true,
                problems: vec![ProblemItem {
                    code: "unreadable",
                    message: format!("the file could not be read: {}", error.kind()),
                    line: None,
                    column: None,
                }],
                warnings: Vec::new(),
                unset: Vec::new(),
            }));
        }
    };
    let changed = text != running;
    let secrets = match secrets {
        Ok(secrets) => secrets,
        Err(error) => {
            return Ok(Json(Problems {
                file,
                changed,
                problems: vec![ProblemItem {
                    code: "secrets_file",
                    message: error.to_string(),
                    line: None,
                    column: None,
                }],
                warnings: Vec::new(),
                unset: Vec::new(),
            }));
        }
    };
    let env: &(dyn SecretSource + Send + Sync) = match &live {
        Some(live) => live.env(),
        None => &ProcessEnv,
    };
    let source = WithSecrets {
        env,
        secrets: &secrets,
    };
    let found = match check::check(&text, &file, &source) {
        Ok(checked) => Problems {
            file,
            changed,
            problems: Vec::new(),
            warnings: check::warnings(&checked.config)
                .into_iter()
                .map(|warning| WarningItem {
                    code: warning.code,
                    route: warning.chain,
                    message: warning.message,
                })
                .chain(models_not_offered(&checked.config, &notes))
                .collect(),
            unset: unset(&checked.config, &source),
        },
        Err(problems) => Problems {
            file,
            changed,
            problems: problems
                .into_iter()
                .map(|problem| ProblemItem {
                    code: problem.code,
                    message: problem.message,
                    line: problem.position.map(|at| at.line),
                    column: problem.position.map(|at| at.column),
                })
                .collect(),
            warnings: Vec::new(),
            unset: Vec::new(),
        },
    };
    Ok(Json(found))
}

/// A warning for each key of a target of a route whose last list of models
/// did not have the target's model, in the order of the routes, their
/// steps and targets, and the keys of each service.
fn models_not_offered(config: &Config, notes: &[KeyNote]) -> Vec<WarningItem> {
    let mut found = Vec::new();
    for (route, chain) in &config.chains {
        for step in &chain.steps {
            for target in &step.targets {
                let Some(entry) = config.providers.get(&target.provider) else {
                    continue;
                };
                for key in &entry.credentials {
                    let offered = key_offers(
                        &entry.kind,
                        notes,
                        &key.to_string(),
                        &target.model,
                        chain.kind,
                    );
                    if offered == Some(false) {
                        found.push(WarningItem {
                            code: "model_not_offered",
                            route: route.clone(),
                            message: format!(
                                "the key `{}` of service `{}` was not offered model `{}` when \
                                 it was last tested, so it may not be able to use it",
                                key.name(),
                                target.provider,
                                shown(&target.model),
                            ),
                        });
                    }
                }
            }
        }
    }
    found
}

/// The variables of the keys `config` uses that `env` does not have, each
/// once, in the order of their names.
fn unset(config: &Config, env: &dyn SecretSource) -> Vec<String> {
    let gateway = config
        .server
        .auth
        .enabled
        .then_some(&config.server.auth.keys)
        .into_iter()
        .flatten();
    let credentials = config
        .providers
        .values()
        .flat_map(|entry| &entry.credentials);
    let missing: BTreeSet<String> = gateway
        .chain(credentials)
        .filter(|key| key.resolve(env).is_err())
        .map(|key| match key.origin() {
            Origin::Env => key.name().to_owned(),
            Origin::SecretsFile => key.to_string(),
        })
        .collect();
    missing.into_iter().collect()
}

/// `target` as `service/model`, its model [`shown`].
fn target(target: &TargetRef) -> String {
    format!("{}/{}", target.provider, shown(&target.model))
}

/// A direct `service/model`, its model [`shown`].
fn shown_direct(name: &str) -> String {
    match name.split_once('/') {
        Some((service, model)) => format!("{service}/{}", shown(model)),
        None => name.to_owned(),
    }
}

/// A duration in whole milliseconds.
fn millis(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// The name of a cause of rest.
fn cause_name(cause: Cause) -> &'static str {
    match cause {
        Cause::Quota => "quota",
        Cause::Auth => "rejected_key",
        Cause::Failures => "failures",
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_model_for_live_audio_takes_no_clips() {
        assert!(takes_clips("gemini", "gemini-3.5-transcribe"));
        assert!(!takes_clips("gemini", "gemini-transcribe-live-1"));
        assert!(takes_clips("no-such-kind", "a-model"));
    }

    #[test]
    fn a_model_streams_when_its_manifest_says_so() {
        const MODEL: &str = "canopylabs/orpheus-v1-english";
        let mut manifest = speakmux_providers::registry::manifest("groq")
            .unwrap()
            .clone();
        let streams_with = |manifest: &mut Manifest, status| {
            let section = manifest.tts.as_mut().unwrap();
            section.capabilities.get_mut("stream").unwrap().status = status;
            streams_speech(manifest, MODEL)
        };
        assert!(streams_with(&mut manifest, CapabilityStatus::Done));
        assert!(streams_with(&mut manifest, CapabilityStatus::Partial));
        assert!(!streams_with(&mut manifest, CapabilityStatus::Planned));
        assert!(!streams_with(&mut manifest, CapabilityStatus::Unsupported));

        // What the manifest says of one model wins over the rest.
        let mut own = manifest.tts.as_ref().unwrap().capabilities["stream"].clone();
        own.status = CapabilityStatus::Done;
        let model = manifest.models.iter_mut().find(|model| model.id == MODEL);
        model.unwrap().capabilities.insert("stream".to_owned(), own);
        assert!(streams_speech(&manifest, MODEL));
        assert!(!streams_speech(&manifest, "another-voice"));
    }
}
