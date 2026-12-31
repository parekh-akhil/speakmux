//! Changing the configuration from the web page: a batch of changes, a
//! reload of the file after a hand edit, an undo to the last backup, a test
//! of a key and the kinds of service the gateway can add.
//!
//! A change names the version of the file it started from; a file that has
//! another is never overwritten (409 `config_changed`). The new text is
//! checked and built as `serve` does before anything is written, and a
//! configuration with a problem is not applied (422 `config_has_problems`).
//! Nothing here sends a key back: a key entered on the page goes to the
//! secrets file and is named by `secret:NAME` from then on.

use std::sync::Arc;

use axum::Extension;
use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use serde::{Deserialize, Serialize};
use speakmux_core::config::ChainKind;
use speakmux_core::config::edit::{self, Change, LanguageSwitch, RouteSwitch};
use speakmux_core::config::{
    Backup, Config, ConfigFiles, Current, FilesError, LOCAL_KIND, MAX_INR_PER_USD, ProxyChoice,
    SecretRef, SecretsFile, WithSecrets, is_variable_name, load,
};
use speakmux_core::speech::{Credential, ProviderContext};
use speakmux_providers::registry::{self, KeyTest};
use speakmux_store::{ModelNote, Test};
use url::Url;
use utoipa::ToSchema;

use super::AdminError;
use super::read::{KeyModels, Reach};
use super::session::blocking;
use crate::app::AppState;
use crate::live::Live;
use crate::models::unix_now;

/// The longest key that may be entered on the page, in bytes.
const MAX_KEY_BYTES: usize = 4_096;

/// The configuration file as the page may change it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ConfigState {
    /// The file, as the gateway was started with it.
    pub file: String,
    /// The version of the file on disk now.
    pub version: Option<String>,
    /// The version of the settings the gateway runs, which the page shows:
    /// what a change names, so that a change is refused while the file
    /// holds a hand edit the gateway does not run yet.
    pub running_version: String,
    /// Whether the gateway runs the file as it is on disk now. After a hand
    /// edit it does not, until the file is reloaded.
    pub applied: bool,
    /// Whether the page may change settings: the gateway runs from a file
    /// it can reload.
    pub can_change: bool,
    /// How many earlier versions Undo can go back to.
    pub backups: usize,
}

/// A batch of changes, made in order, saved and applied together.
#[derive(Debug, Deserialize, ToSchema)]
pub struct Changes {
    /// The version of the file the changes start from.
    pub version: String,
    /// The changes.
    pub changes: Vec<ChangeBody>,
}

/// One change.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ChangeBody {
    /// Adds a service with one key.
    AddService {
        /// Its name in the file: letters, digits, `_` and `-`.
        name: String,
        /// Its kind, one of `GET /kinds`.
        kind: String,
        /// Its address, for a kind that needs one.
        base_url: Option<String>,
        /// The name the page shows.
        display_name: Option<String>,
        /// Its key, for a kind that needs one.
        key: Option<KeyBody>,
    },
    /// Removes a service.
    RemoveService {
        /// The service.
        name: String,
    },
    /// Adds a key to a service, or turns on one that was turned off.
    AddKey {
        /// The service.
        service: String,
        /// The key.
        key: KeyBody,
    },
    /// Turns a key off: it leaves the service's list. A key of the secrets
    /// file stays there.
    RemoveKey {
        /// The service.
        service: String,
        /// The key, `env:NAME` or `secret:NAME`.
        key: String,
    },
    /// Moves a key from an environment variable to the secrets file: keeps it
    /// there under the name of the variable, and writes `secret:NAME` in
    /// every place that has `env:NAME`.
    ImportKey {
        /// The name of the variable.
        name: String,
        /// The key. It is never sent back.
        #[schema(value_type = String)]
        value: Hidden,
    },
    /// Sets or removes the name the page shows for a service.
    ServiceDisplayName {
        /// The service.
        service: String,
        /// The name, or none to remove it.
        display_name: Option<String>,
    },
    /// Adds a route with one step, which tries its targets in order.
    AddRoute {
        /// Its name, which a request names as its model: letters, digits,
        /// `_` and `-`.
        name: String,
        /// `stt` or `tts`.
        side: SideName,
        /// Its targets, each `service/model`, at least one.
        targets: Vec<String>,
    },
    /// Sets or removes the name the page shows for a route.
    RouteDisplayName {
        /// The route.
        route: String,
        /// The name, or none to remove it.
        display_name: Option<String>,
    },
    /// Moves a step of a route.
    MoveStep {
        /// The route.
        route: String,
        /// Where the step is, from 0.
        from: usize,
        /// Where it goes, from 0.
        to: usize,
    },
    /// Moves a target within a step.
    MoveTarget {
        /// The route.
        route: String,
        /// The step, from 0.
        step: usize,
        /// Where the target is, from 0.
        from: usize,
        /// Where it goes, from 0.
        to: usize,
    },
    /// Adds a target at the end of a step.
    AddTarget {
        /// The route.
        route: String,
        /// The step, from 0.
        step: usize,
        /// The target, `service/model`.
        target: String,
    },
    /// Puts another target in the place of one of a step.
    ReplaceTarget {
        /// The route.
        route: String,
        /// The step, from 0.
        step: usize,
        /// Where the target is, from 0.
        place: usize,
        /// The new target, `service/model`.
        to: String,
    },
    /// Sets the models a service serves on one side, or with none, removes
    /// its list, so it serves every model its kind lists.
    ServiceModels {
        /// The service.
        service: String,
        /// `stt` or `tts`.
        side: SideName,
        /// The models, in order.
        models: Option<Vec<String>>,
    },
    /// Turns a switch of a route on or off.
    Switch {
        /// The route.
        route: String,
        /// `retry`, `fallback` or `health`.
        switch: SwitchName,
        /// On or off.
        on: bool,
    },
    /// Whether apps need a key: `enabled` of `[server.auth]`. Turning it
    /// off is refused unless `listen` is a loopback address.
    RequireKeys {
        /// On or off.
        on: bool,
    },
    /// Adds a voice alias with a voice for each target.
    AddAlias {
        /// Its name: lowercase letters, digits, `_` and `-`.
        name: String,
        /// The name the page shows.
        display_name: Option<String>,
        /// Its voices, at least one.
        voices: Vec<AliasVoiceBody>,
    },
    /// Removes a voice alias. Refused while a route uses it as its default
    /// voice.
    RemoveAlias {
        /// The alias.
        name: String,
    },
    /// Renames a voice alias, and every route's default voice that names
    /// it.
    RenameAlias {
        /// The alias.
        from: String,
        /// Its new name.
        to: String,
    },
    /// Sets or removes an alias's voice for one target.
    AliasVoice {
        /// The alias.
        alias: String,
        /// `service` or `service/model`.
        target: String,
        /// The voice, or none to remove it.
        voice: Option<String>,
    },
    /// Sets or removes the name the page shows for an alias.
    AliasDisplayName {
        /// The alias.
        alias: String,
        /// The name, or none to remove it.
        display_name: Option<String>,
    },
    /// Sets or removes a speech route's default voice.
    RouteVoice {
        /// The route.
        route: String,
        /// An alias or a service's own voice, or none to remove it.
        voice: Option<String>,
    },
    /// Sets or removes a speech route's default language.
    RouteLanguage {
        /// The route.
        route: String,
        /// A language code such as `hi` or `en-GB`, or none to remove it.
        language: Option<String>,
    },
    /// Turns a switch of `[language]` on or off.
    Language {
        /// `detect` or `enforce`.
        switch: LanguageSwitchName,
        /// On or off.
        on: bool,
    },
    /// Adds an outbound proxy.
    AddProxy {
        /// Its name in the file: lowercase letters, digits, `_` and `-`.
        name: String,
        /// Its address, `http://`, `https://` or `socks5://`, without a user
        /// name or a password.
        url: String,
        /// The user name it asks for, or `env:NAME` or `secret:NAME`.
        username: Option<String>,
        /// The password that goes with it.
        password: Option<KeyBody>,
    },
    /// Changes the address of a proxy.
    ProxyAddress {
        /// The proxy.
        name: String,
        /// Its new address.
        url: String,
    },
    /// Sets the user name and the password of a proxy, or with none,
    /// removes them.
    ProxySignIn {
        /// The proxy.
        name: String,
        /// The user name, or `env:NAME` or `secret:NAME`.
        username: Option<String>,
        /// The password that goes with it.
        password: Option<KeyBody>,
    },
    /// Removes a proxy. Refused while a service, a key or the gateway uses
    /// it. Its password stays in the secrets file.
    RemoveProxy {
        /// The proxy.
        name: String,
    },
    /// What every call goes through when nothing else names a proxy for it.
    NetworkProxy {
        /// A proxy, `direct` for none, or null to go by the environment.
        proxy: Option<String>,
    },
    /// The proxy of a service.
    ServiceProxy {
        /// The service.
        service: String,
        /// A proxy, `direct` for none, or null for the gateway's own.
        proxy: Option<String>,
    },
    /// The proxy of one key of a service.
    KeyProxy {
        /// The service.
        service: String,
        /// The key, `env:NAME` or `secret:NAME`.
        key: String,
        /// A proxy, `direct` for none, or null for the service's own.
        proxy: Option<String>,
    },
    /// What an app with leave reaches of the provider's own API at
    /// `/passthrough/<service>/`.
    ServicePassthrough {
        /// The service.
        service: String,
        /// `off`, `speech` for its speech endpoints and list of models, or
        /// `all`.
        passthrough: Reach,
    },
    /// Turns the metrics of the owner's own monitoring on or off: `enabled` of
    /// `[metrics]`.
    Metrics {
        /// On or off.
        on: bool,
    },
    /// Turns the usage counts for the speakmux project on or off: `enabled`
    /// of `[telemetry]`.
    Telemetry {
        /// On or off.
        on: bool,
    },
    /// Sets or removes the key that reading the metrics takes. Without one,
    /// only this computer is answered.
    MetricsKey {
        /// The key, or null to remove it. One that was in the secrets file
        /// stays there.
        key: Option<KeyBody>,
    },
    /// Sets the rupees to a dollar that a price in rupees is converted at,
    /// `inr_per_usd` of `[usage]`, kept to two decimals; none removes it, so
    /// the default applies. It must be above 0 and at most 10000.
    UsageRate {
        /// The rate, or none for the default.
        inr_per_usd: Option<f64>,
    },
}

/// A key in a request. Its `Debug` output does not show it.
#[derive(Deserialize)]
#[serde(transparent)]
pub struct Hidden(String);

impl std::fmt::Debug for Hidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("(hidden)")
    }
}

/// The voice of a new alias for one target.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AliasVoiceBody {
    /// `service` or `service/model`.
    pub target: String,
    /// The voice.
    pub voice: String,
}

/// A switch of `[language]`.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSwitchName {
    /// Find the language of a text to speak from its script.
    Detect,
    /// Hold a model that lists its languages to them.
    Enforce,
}

/// A side of a service.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SideName {
    /// Speech to text.
    Stt,
    /// Text to speech.
    Tts,
}

impl From<SideName> for ChainKind {
    fn from(side: SideName) -> Self {
        match side {
            SideName::Stt => Self::Stt,
            SideName::Tts => Self::Tts,
        }
    }
}

/// A switch of a route.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SwitchName {
    /// Retries of the same target.
    Retry,
    /// Going on to the next target.
    Fallback,
    /// Resting a target that keeps failing.
    Health,
}

/// A key, as the page gives it.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum KeyBody {
    /// An environment variable the gateway reads, `env:NAME`.
    Env(String),
    /// A key already in the secrets file, `secret:NAME`.
    Secret(String),
    /// A key pasted on the page, to be kept in the secrets file under
    /// `name`.
    NewSecret {
        /// Its name in the secrets file: letters, digits and `_`, not
        /// starting with a digit.
        name: String,
        /// The key. It is never sent back.
        value: String,
    },
}

impl std::fmt::Debug for KeyBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Env(name) => write!(f, "env:{name}"),
            Self::Secret(name) | Self::NewSecret { name, .. } => write!(f, "secret:{name}"),
        }
    }
}

/// The version an undo starts from.
#[derive(Debug, Deserialize, ToSchema)]
pub struct Undo {
    /// The version of the file now.
    pub version: String,
}

/// What a save, a reload or an undo applied.
#[derive(Debug, Serialize, ToSchema)]
pub struct Applied {
    /// The version of the file now.
    pub version: String,
    /// Settings that changed but take effect only when the gateway is
    /// restarted, such as `listen`.
    pub restart_needed: Vec<&'static str>,
    /// How many earlier versions Undo can go back to.
    pub backups: usize,
}

/// A key to test: one of a service, by its reference, or one not saved
/// yet, with the kind and address it is for.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum KeyToTest {
    /// A key of a service, on or off.
    Saved {
        /// The service.
        service: String,
        /// The key, `env:NAME` or `secret:NAME`.
        key: String,
    },
    /// A key not saved yet.
    New {
        /// The kind of service.
        kind: String,
        /// The address, for a kind that needs one.
        base_url: Option<String>,
        /// The key.
        key: KeyBody,
        /// The proxy the test goes through, or `direct` for none; without
        /// it, the gateway's own.
        proxy: Option<String>,
    },
}

/// What a test of a key found.
#[derive(Debug, Serialize, ToSchema)]
pub struct KeyTested {
    /// `works`, `rejected`, `unknown` (the test could not tell) or
    /// `not_offered` (the service has no test that costs nothing).
    pub result: &'static str,
    /// The provider's message, which holds no key.
    pub message: Option<String>,
    /// When it was tested, in seconds since 1970.
    pub tested_at: u64,
    /// The models the key may use, when the test read them: for a key that
    /// works and whose service lists its models with a call that costs
    /// nothing. For a saved key the list is kept, in place of the last one.
    pub models: Option<KeyModels>,
}

/// A kind of service the gateway can add.
#[derive(Debug, Serialize, ToSchema)]
pub struct Kind {
    /// The kind, as `kind` writes it.
    pub kind: &'static str,
    /// Its name, from its manifest.
    pub name: String,
    /// Whether it needs a `base_url`.
    pub needs_base_url: bool,
    /// Whether it needs a key. The models on this computer do not.
    pub needs_key: bool,
    /// Whether it serves speech to text.
    pub stt: bool,
    /// Whether it serves text to speech.
    pub tts: bool,
    /// The models its manifest lists, each with its side; empty for a kind
    /// whose models are the user's own (`openai_compatible`).
    pub models: Vec<KindModel>,
    /// Whether a test of a key reads the key's own list of models, so a
    /// model missing from it is one the key may not use. `false` for a kind
    /// that gives every key the same list (Gemini).
    pub lists_per_key: bool,
}

/// A model a kind's manifest lists.
#[derive(Debug, Serialize, ToSchema)]
pub struct KindModel {
    /// The model.
    pub id: String,
    /// `stt` or `tts`.
    pub side: &'static str,
}

/// The configuration file: its version, whether it is applied and whether
/// the page may change it.
#[utoipa::path(
    get,
    path = "/config",
    tag = "settings",
    responses((status = 200, description = "The configuration file", body = ConfigState))
)]
pub(crate) async fn config_state(
    State(state): State<AppState>,
    live: Option<Extension<Arc<Live>>>,
) -> Result<Json<ConfigState>, AdminError> {
    let live = live.map(|Extension(live)| live);
    let file = state.config_name().to_owned();
    let Some(files) = files_of(&state, live.as_ref()) else {
        return Ok(Json(ConfigState {
            file,
            version: None,
            running_version: edit_version(state.config_text()),
            applied: true,
            can_change: false,
            backups: 0,
        }));
    };
    let running = edit_version(state.config_text());
    let (current, backups) = read_files(files).await?;
    Ok(Json(ConfigState {
        file,
        applied: current.as_ref().is_some_and(|now| now.version == running),
        running_version: running,
        version: current.map(|now| now.version),
        can_change: live.is_some(),
        backups,
    }))
}

/// Makes a batch of changes, saves them and applies them.
#[utoipa::path(
    post,
    path = "/config/changes",
    tag = "settings",
    request_body = Changes,
    responses(
        (status = 200, description = "Saved and applied", body = Applied),
        (status = 409, description = "The file changed since the page read it (`config_changed`), or the gateway cannot reload (`not_reloadable`)"),
        (status = 422, description = "A change finds nothing to change (`invalid_change`), or the result has problems (`config_has_problems`); nothing was written"),
    )
)]
pub(crate) async fn save(
    State(state): State<AppState>,
    live: Option<Extension<Arc<Live>>>,
    body: Result<Json<Changes>, JsonRejection>,
) -> Result<Json<Applied>, AdminError> {
    let Extension(live) = live.ok_or(AdminError::NotReloadable)?;
    let Json(body) = body.map_err(|_| AdminError::InvalidRequest)?;
    let _turn = live.turn().await;
    let files = live.files().clone();
    let (current, mut secrets) = read_both(files.clone()).await?;
    if current.version != body.version {
        return Err(AdminError::ConfigChanged(current.version));
    }
    let mut added = Vec::new();
    let mut changes = Vec::with_capacity(body.changes.len());
    let mut wrote_secrets = false;
    for change in body.changes {
        changes.extend(change_of(
            change,
            &mut secrets,
            &mut added,
            &mut wrote_secrets,
        )?);
    }
    let text = edit::apply(&current.text, &changes)
        .map_err(|error| AdminError::InvalidChange(error.to_string()))?;
    let next = live
        .build(&text, &secrets)
        .await
        .map_err(AdminError::ConfigProblems)?;
    let new_version = speakmux_core::config::version(&text);
    let version = body.version.clone();
    let kept = secrets.clone();
    let saved = on_disk(move || {
        files.save(&version, &text, wrote_secrets.then_some(&kept))?;
        files.backup_count()
    })
    .await?;
    let restart_needed = live.switch(next);
    if let Some(admin) = state.admin() {
        let now = unix_now();
        blocking(admin, move |store| {
            added
                .iter()
                .try_for_each(|(reference, service)| store.key_added(reference, service, now))
        })
        .await?;
    }
    let kinds: Vec<&str> = changes.iter().map(Change::kind).collect();
    tracing::info!(changes = ?kinds, version = %new_version, "settings saved and applied");
    Ok(Json(Applied {
        version: new_version,
        restart_needed,
        backups: saved,
    }))
}

/// Reloads the configuration file, after a hand edit: checked and built as
/// `serve` does, and applied only when it has no problem.
#[utoipa::path(
    post,
    path = "/config/reload",
    tag = "settings",
    responses(
        (status = 200, description = "Reloaded and applied", body = Applied),
        (status = 409, description = "The gateway cannot reload (`not_reloadable`)"),
        (status = 422, description = "The file has problems (`config_has_problems`); nothing changed"),
    )
)]
pub(crate) async fn reload(
    live: Option<Extension<Arc<Live>>>,
) -> Result<Json<Applied>, AdminError> {
    let Extension(live) = live.ok_or(AdminError::NotReloadable)?;
    let _turn = live.turn().await;
    let (current, secrets) = read_both(live.files().clone()).await?;
    let next = live
        .build(&current.text, &secrets)
        .await
        .map_err(AdminError::ConfigProblems)?;
    let restart_needed = live.switch(next);
    let backups = read_files(live.files().clone()).await?.1;
    tracing::info!(version = %current.version, "configuration reloaded from the file");
    Ok(Json(Applied {
        version: current.version,
        restart_needed,
        backups,
    }))
}

/// Goes back to the version of the file before the last save or undo.
#[utoipa::path(
    post,
    path = "/config/undo",
    tag = "settings",
    request_body = Undo,
    responses(
        (status = 200, description = "Gone back and applied", body = Applied),
        (status = 404, description = "There is no earlier version (`no_backup`)"),
        (status = 409, description = "The file changed since the page read it (`config_changed`), or the gateway cannot reload (`not_reloadable`)"),
        (status = 422, description = "The earlier version has problems now (`config_has_problems`); nothing changed"),
    )
)]
pub(crate) async fn undo(
    live: Option<Extension<Arc<Live>>>,
    body: Result<Json<Undo>, JsonRejection>,
) -> Result<Json<Applied>, AdminError> {
    let Extension(live) = live.ok_or(AdminError::NotReloadable)?;
    let Json(body) = body.map_err(|_| AdminError::InvalidRequest)?;
    let _turn = live.turn().await;
    let files = live.files().clone();
    let (current, secrets) = read_both(files.clone()).await?;
    if current.version != body.version {
        return Err(AdminError::ConfigChanged(current.version));
    }
    let finding = files.clone();
    let backup = on_disk(move || finding.newest_backup())
        .await?
        .ok_or(AdminError::NoBackup)?;
    let backup = Backup {
        text: keeping_a_no(backup.text, live.state().config()),
        ..backup
    };
    let next = live
        .build(&backup.text, &secrets)
        .await
        .map_err(AdminError::ConfigProblems)?;
    let (version, backups) = on_disk(move || {
        let version = files.restore(&body.version, &backup)?;
        Ok((version, files.backup_count()?))
    })
    .await?;
    let restart_needed = live.switch(next);
    tracing::info!(%version, "settings went back to the version before the last save");
    Ok(Json(Applied {
        version,
        restart_needed,
        backups,
    }))
}

/// `text`, an earlier version of the file, with the usage counts for the project
/// off while `now` has them off: only an answer to the question turns them on,
/// and a no stays one. A text that cannot be read is left as it is, for the
/// check that comes next to say why.
fn keeping_a_no(text: String, now: &Config) -> String {
    let Ok(then) = load(&text, "config.toml") else {
        return text;
    };
    let (now, then) = (&now.telemetry, &then.telemetry);
    if now.enabled || !(then.enabled || now.decided && !then.decided) {
        return text;
    }
    edit::apply(&text, &[Change::Telemetry { on: false }]).unwrap_or(text)
}

/// Tests a key with a call that costs nothing, such as the list of models.
/// The result of a saved key is kept, and the page shows it with the key.
#[utoipa::path(
    post,
    path = "/keys/test",
    tag = "settings",
    request_body = KeyToTest,
    responses(
        (status = 200, description = "What the test found", body = KeyTested),
        (status = 422, description = "No such service or key, or a key that is not set (`invalid_change`)"),
    )
)]
pub(crate) async fn test_key(
    State(state): State<AppState>,
    live: Option<Extension<Arc<Live>>>,
    body: Result<Json<KeyToTest>, JsonRejection>,
) -> Result<Json<KeyTested>, AdminError> {
    let live = live.map(|Extension(live)| live);
    let Json(body) = body.map_err(|_| AdminError::InvalidRequest)?;
    let secrets = match files_of(&state, live.as_ref()) {
        Some(files) => on_disk(move || Ok(files.secrets()?)).await?,
        None => SecretsFile::default(),
    };
    let (kind, base_url, context, saved) = {
        let env: &(dyn speakmux_core::config::SecretSource + Send + Sync) = match &live {
            Some(live) => live.env(),
            None => &speakmux_core::config::ProcessEnv,
        };
        let source = WithSecrets {
            env,
            secrets: &secrets,
        };
        key_to_test(&state, body, &source)?
    };
    let tested = registry::test_key(&kind, base_url.as_ref(), context)
        .await
        .map_err(|error| AdminError::InvalidChange(error.message().to_owned()))?;
    let (test, message, listed) = match tested {
        KeyTest::Works(listed) => (Test::Works, None, listed),
        KeyTest::Rejected(message) => (Test::Rejected, Some(message), None),
        KeyTest::Unknown(message) => (Test::Unknown, Some(message), None),
        KeyTest::NotOffered => (Test::NotOffered, None, None),
    };
    let tested_at = unix_now();
    let listed = listed.map(|models| speakmux_store::KeyModels {
        read_at: tested_at,
        models: models
            .into_iter()
            .map(|model| ModelNote {
                id: model.id,
                side: model.side.map(|side| side.name().to_owned()),
                voices: model.voices,
            })
            .collect(),
    });
    if let (Some(reference), Some(admin)) = (saved, state.admin()) {
        let note = message.clone();
        let kept = listed.clone();
        blocking(admin, move |store| {
            let reference = reference.to_string();
            store.key_tested(&reference, test, note.as_deref(), tested_at)?;
            store.key_models(
                &reference,
                kept.as_ref()
                    .map(|kept| (kept.read_at, kept.models.as_slice())),
            )
        })
        .await?;
    }
    Ok(Json(KeyTested {
        result: test.name(),
        message,
        tested_at,
        models: listed.map(|listed| KeyModels::of(&kind, &listed)),
    }))
}

/// The kinds of service the gateway can add. The models on this computer are
/// one of them when speakmux was built with what runs them.
#[utoipa::path(
    get,
    path = "/kinds",
    tag = "settings",
    responses((status = 200, description = "Every kind, in the order of their names", body = [Kind]))
)]
pub(crate) async fn kinds(State(state): State<AppState>) -> Json<Vec<Kind>> {
    let speaks_itself = state
        .admin()
        .is_some_and(|admin| admin.local_models().built_in());
    let kinds = registry::kinds()
        .iter()
        .filter(|kind| **kind != LOCAL_KIND || speaks_itself)
        .filter_map(|kind| {
            let sides = registry::sides(kind)?;
            Some(Kind {
                kind,
                name: registry::manifest(kind)
                    .map_or_else(|| (*kind).to_owned(), |m| m.name.clone()),
                needs_base_url: registry::needs_base_url(kind)?,
                needs_key: registry::needs_key(kind)?,
                stt: sides.stt,
                tts: sides.tts,
                models: registry::known_models(kind)
                    .into_iter()
                    .map(|(id, side)| KindModel {
                        id,
                        side: side.name(),
                    })
                    .collect(),
                lists_per_key: registry::lists_per_key(kind),
            })
        })
        .collect();
    Json(kinds)
}

/// What a test needs of `body`: the kind, the address, the key with the
/// HTTP client its calls leave through and, for a saved key, its reference.
fn key_to_test(
    state: &AppState,
    body: KeyToTest,
    source: &WithSecrets<'_>,
) -> Result<(String, Option<Url>, ProviderContext, Option<SecretRef>), AdminError> {
    let through = |route, credential| {
        let client = state.clients().get(route).cloned();
        client
            .map(|client| ProviderContext::new(client, credential))
            .ok_or_else(|| AdminError::InvalidChange("there is no such proxy".to_owned()))
    };
    Ok(match body {
        KeyToTest::Saved { service, key } => {
            let entry = state.config().providers.get(&service).ok_or_else(|| {
                AdminError::InvalidChange(format!("there is no service `{service}`"))
            })?;
            let reference = reference(&key)?;
            let credential = reference
                .resolve(source)
                .map_err(|error| AdminError::InvalidChange(error.message))?;
            let base_url = entry.base_url.clone();
            let route = state.config().route_of(&service, &reference);
            let context = through(route, credential)?;
            (entry.kind.clone(), base_url, context, Some(reference))
        }
        KeyToTest::New {
            kind,
            base_url,
            key,
            proxy,
        } => {
            let base_url = base_url
                .map(|text| {
                    Url::parse(&text).map_err(|_| {
                        AdminError::InvalidChange(
                            "the address is not a URL that starts with `http://` or `https://`"
                                .to_owned(),
                        )
                    })
                })
                .transpose()?;
            let credential = match key {
                KeyBody::NewSecret { value, .. } => Credential::new(checked_value(&value)?),
                KeyBody::Env(name) => env_ref(&name)?
                    .resolve(source)
                    .map_err(|error| AdminError::InvalidChange(error.message))?,
                KeyBody::Secret(name) => secret_ref(&name)?
                    .resolve(source)
                    .map_err(|error| AdminError::InvalidChange(error.message))?,
            };
            let choice = proxy.as_deref().map(ProxyChoice::of);
            let route = choice.as_ref().map_or_else(
                || state.config().route_to(base_url.as_ref()),
                ProxyChoice::route,
            );
            let context = through(route, credential)?;
            (kind, base_url, context, None)
        }
    })
}

/// The files of the configuration, when the gateway runs from one.
pub(crate) fn files_of(state: &AppState, live: Option<&Arc<Live>>) -> Option<ConfigFiles> {
    match live {
        Some(live) => Some(live.files().clone()),
        None => state
            .admin()
            .and_then(|admin| admin.config_path().cloned())
            .map(ConfigFiles::at),
    }
}

/// The version of `text`.
fn edit_version(text: &str) -> String {
    speakmux_core::config::version(text)
}

/// The configuration file and how many backups it has; `None` for a file
/// that cannot be read.
async fn read_files(files: ConfigFiles) -> Result<(Option<Current>, usize), AdminError> {
    on_disk(move || Ok((files.read().ok(), files.backup_count()?))).await
}

/// The configuration file and the secrets file.
async fn read_both(files: ConfigFiles) -> Result<(Current, SecretsFile), AdminError> {
    let read = on_disk(move || Ok((files.read()?, files.secrets()))).await?;
    let (current, secrets) = read;
    let secrets = secrets.map_err(|error| AdminError::ConfigProblems(vec![error.to_string()]))?;
    Ok((current, secrets))
}

/// Runs `call` on a blocking thread; an error of the files is logged and
/// answered as such.
async fn on_disk<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, FilesError> + Send + 'static,
) -> Result<T, AdminError> {
    match tokio::task::spawn_blocking(call).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(FilesError::Changed { version, .. })) => Err(AdminError::ConfigChanged(version)),
        Ok(Err(FilesError::NoBackup { .. })) => Err(AdminError::NoBackup),
        Ok(Err(error)) => {
            tracing::error!(%error, "the configuration files could not be read or written");
            Err(AdminError::Files)
        }
        Err(error) => {
            tracing::error!(%error, "a task on the configuration files stopped");
            Err(AdminError::Files)
        }
    }
}

/// The changes of the core for `body`: one, or two for an alias added with
/// a display name. A key pasted on the page goes into `secrets`, and every
/// key added is noted in `added` with its service.
fn change_of(
    body: ChangeBody,
    secrets: &mut SecretsFile,
    added: &mut Vec<(String, String)>,
    wrote_secrets: &mut bool,
) -> Result<Vec<Change>, AdminError> {
    let mut keep = |secrets: &mut SecretsFile, name: &str, value: &str| {
        let reference = secret_ref(name)?;
        let value = checked_value(value)?;
        if secrets.get(name).is_some_and(|kept| kept != value) {
            return Err(AdminError::InvalidChange(format!(
                "the secrets file already has a key `{name}`; choose another name"
            )));
        }
        secrets.set(name, &value);
        *wrote_secrets = true;
        Ok(reference)
    };
    let mut reference_of = |key: KeyBody| -> Result<SecretRef, AdminError> {
        Ok(match key {
            KeyBody::Env(name) => env_ref(&name)?,
            KeyBody::Secret(name) => {
                let reference = secret_ref(&name)?;
                if !secrets.has(&name) {
                    return Err(AdminError::InvalidChange(format!(
                        "the secrets file has no key `{name}`"
                    )));
                }
                reference
            }
            KeyBody::NewSecret { name, value } => keep(secrets, &name, &value)?,
        })
    };
    let mut key_of = |service: &str, key: KeyBody| -> Result<SecretRef, AdminError> {
        let reference = reference_of(key)?;
        added.push((reference.to_string(), service.to_owned()));
        Ok(reference)
    };
    Ok(vec![match body {
        ChangeBody::AddService {
            name,
            kind,
            base_url,
            display_name,
            key,
        } => {
            let key = key.map(|key| key_of(&name, key)).transpose()?;
            Change::AddService {
                name,
                kind,
                base_url,
                display_name: display_name.filter(|text| !text.trim().is_empty()),
                key,
            }
        }
        ChangeBody::RemoveService { name } => Change::RemoveService { name },
        ChangeBody::AddKey { service, key } => {
            let key = key_of(&service, key)?;
            Change::AddKey { service, key }
        }
        ChangeBody::RemoveKey { service, key } => Change::RemoveKey {
            service,
            key: reference(&key)?,
        },
        ChangeBody::ImportKey { name, value } => {
            keep(secrets, &name, &value.0)?;
            Change::ImportKey { name }
        }
        ChangeBody::ServiceDisplayName {
            service,
            display_name,
        } => Change::ServiceDisplayName {
            service,
            display_name,
        },
        ChangeBody::AddRoute {
            name,
            side,
            targets,
        } => Change::AddRoute {
            name,
            kind: side.into(),
            targets,
        },
        ChangeBody::RouteDisplayName {
            route,
            display_name,
        } => Change::RouteDisplayName {
            route,
            display_name,
        },
        ChangeBody::MoveStep { route, from, to } => Change::MoveStep { route, from, to },
        ChangeBody::MoveTarget {
            route,
            step,
            from,
            to,
        } => Change::MoveTarget {
            route,
            step,
            from,
            to,
        },
        ChangeBody::AddTarget {
            route,
            step,
            target,
        } => Change::AddTarget {
            route,
            step,
            target,
        },
        ChangeBody::ReplaceTarget {
            route,
            step,
            place,
            to,
        } => Change::ReplaceTarget {
            route,
            step,
            place,
            to,
        },
        ChangeBody::ServiceModels {
            service,
            side,
            models,
        } => Change::ServiceModels {
            service,
            side: side.into(),
            models,
        },
        ChangeBody::Switch { route, switch, on } => Change::Switch {
            route,
            switch: match switch {
                SwitchName::Retry => RouteSwitch::Retry,
                SwitchName::Fallback => RouteSwitch::Fallback,
                SwitchName::Health => RouteSwitch::Health,
            },
            on,
        },
        ChangeBody::RequireKeys { on } => Change::RequireKeys { on },
        ChangeBody::AddAlias {
            name,
            display_name,
            voices,
        } => {
            let display_name = display_name.filter(|text| !text.trim().is_empty());
            let voices = voices
                .into_iter()
                .map(|voice| (voice.target, voice.voice))
                .collect();
            let add = Change::AddAlias {
                name: name.clone(),
                voices,
            };
            return Ok(match display_name {
                Some(display_name) => vec![
                    add,
                    Change::AliasDisplayName {
                        alias: name,
                        display_name: Some(display_name),
                    },
                ],
                None => vec![add],
            });
        }
        ChangeBody::RemoveAlias { name } => Change::RemoveAlias { name },
        ChangeBody::RenameAlias { from, to } => Change::RenameAlias { from, to },
        ChangeBody::AliasVoice {
            alias,
            target,
            voice,
        } => Change::AliasVoice {
            alias,
            target,
            voice,
        },
        ChangeBody::AliasDisplayName {
            alias,
            display_name,
        } => Change::AliasDisplayName {
            alias,
            display_name,
        },
        ChangeBody::RouteVoice { route, voice } => Change::RouteVoice { route, voice },
        ChangeBody::RouteLanguage { route, language } => Change::RouteLanguage { route, language },
        ChangeBody::Language { switch, on } => Change::Language {
            switch: match switch {
                LanguageSwitchName::Detect => LanguageSwitch::Detect,
                LanguageSwitchName::Enforce => LanguageSwitch::Enforce,
            },
            on,
        },
        ChangeBody::AddProxy {
            name,
            url,
            username,
            password,
        } => Change::AddProxy {
            name,
            url,
            username: filled(username),
            password: password.map(&mut reference_of).transpose()?,
        },
        ChangeBody::ProxyAddress { name, url } => Change::ProxyAddress { name, url },
        ChangeBody::ProxySignIn {
            name,
            username,
            password,
        } => Change::ProxySignIn {
            name,
            username: filled(username),
            password: password.map(&mut reference_of).transpose()?,
        },
        ChangeBody::RemoveProxy { name } => Change::RemoveProxy { name },
        ChangeBody::NetworkProxy { proxy } => Change::NetworkProxy { proxy },
        ChangeBody::ServiceProxy { service, proxy } => Change::ServiceProxy { service, proxy },
        ChangeBody::KeyProxy {
            service,
            key,
            proxy,
        } => Change::KeyProxy {
            service,
            key: reference(&key)?,
            proxy,
        },
        ChangeBody::ServicePassthrough {
            service,
            passthrough,
        } => Change::ServicePassthrough {
            service,
            passthrough: passthrough.into(),
        },
        ChangeBody::Metrics { on } => Change::Metrics { on },
        ChangeBody::Telemetry { on } => Change::Telemetry { on },
        ChangeBody::MetricsKey { key } => Change::MetricsKey {
            key: key.map(&mut reference_of).transpose()?,
        },
        ChangeBody::UsageRate { inr_per_usd } => Change::UsageRate {
            hundredths: inr_per_usd.map(hundredths_of_rate).transpose()?,
        },
    }])
}

/// `text` without the spaces around it, when that leaves anything.
fn filled(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// `rate`, rupees to a dollar, in hundredths, rounded.
///
/// # Errors
///
/// `InvalidChange` when the rate is not a number, is 0 or less, or is over
/// [`MAX_INR_PER_USD`].
fn hundredths_of_rate(rate: f64) -> Result<u32, AdminError> {
    if !rate.is_finite() || rate <= 0.0 || rate > MAX_INR_PER_USD {
        return Err(AdminError::InvalidChange(format!(
            "`inr_per_usd` must be above 0 and at most {MAX_INR_PER_USD}"
        )));
    }
    let hundredths = (rate * 100.0).round();
    if hundredths < 1.0 {
        return Err(AdminError::InvalidChange(
            "`inr_per_usd` must be at least 0.01".to_owned(),
        ));
    }
    // At most 1,000,000 after the check above, so the cast keeps every digit.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Ok(hundredths as u32)
}

/// A reference written `env:NAME` or `secret:NAME`.
fn reference(text: &str) -> Result<SecretRef, AdminError> {
    SecretRef::parse(text).ok_or_else(|| {
        AdminError::InvalidChange(
            "a key is named `env:NAME` or `secret:NAME`, NAME being letters, digits and `_`, not \
             starting with a digit"
                .to_owned(),
        )
    })
}

fn env_ref(name: &str) -> Result<SecretRef, AdminError> {
    if is_variable_name(name) {
        reference(&format!("env:{name}"))
    } else {
        Err(bad_name())
    }
}

fn secret_ref(name: &str) -> Result<SecretRef, AdminError> {
    SecretRef::secret(name).ok_or_else(bad_name)
}

fn bad_name() -> AdminError {
    AdminError::InvalidChange(
        "a key's name is letters, digits and `_`, not starting with a digit".to_owned(),
    )
}

/// A key pasted on the page, without the spaces around it: not empty, on
/// one line, at most [`MAX_KEY_BYTES`].
fn checked_value(value: &str) -> Result<String, AdminError> {
    let value = value.trim();
    if value.is_empty() || value.len() > MAX_KEY_BYTES || value.chars().any(char::is_control) {
        return Err(AdminError::InvalidChange(format!(
            "a key is one line of at most {MAX_KEY_BYTES} characters"
        )));
    }
    Ok(value.to_owned())
}
