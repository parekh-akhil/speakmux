//! The speech models on this computer: which there are, downloading one and
//! removing one ([`speakmux_local`]).
//!
//! A download goes on in the gateway when the page is closed; the list says
//! how far it is. Nothing is downloaded before its licence is agreed to.

use std::path::Path as FilePath;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use speakmux_core::config::{Config, folder_of};
use speakmux_core::routing::chain::Providers;
use speakmux_local::Library;
use speakmux_local::downloads::{Catalogue, Downloads, Standing};
use speakmux_local::host::{Host, Start};
use speakmux_local::models::{Model, Side};
use speakmux_local::shelf::Shelf;
use speakmux_providers::local::{self, Speech};
use tokio::task::spawn_blocking;
use utoipa::ToSchema;

use super::{Admin, AdminError};
use crate::app::AppState;

/// The models that a gateway offers for this computer, and their downloads.
/// Cloning it is cheap: the clones share one value.
#[derive(Debug, Clone)]
pub struct LocalModels {
    downloads: Downloads,
    library: Option<Library>,
    host: Option<Host>,
}

impl Default for LocalModels {
    /// The models speakmux offers, for the speech library of this build.
    fn default() -> Self {
        Self::new(Catalogue::default(), speakmux_local::library())
    }
}

impl LocalModels {
    /// The models of `catalogue`, to be run by `library`. Without one, none
    /// can be downloaded.
    #[must_use]
    pub fn new(catalogue: Catalogue, library: Option<Library>) -> Self {
        Self {
            downloads: Downloads::new(catalogue),
            library,
            host: None,
        }
    }

    /// Whether this speakmux has what runs them.
    pub(super) fn built_in(&self) -> bool {
        self.library.is_some()
    }

    /// The same models, run in processes that `program` starts. Without it, a
    /// request for one is refused.
    #[must_use]
    pub fn run_by(self, program: impl Start + 'static) -> Self {
        Self {
            host: Some(Host::new(program)),
            ..self
        }
    }

    /// Stops every download and keeps what came of it, for a program that
    /// ends.
    pub(super) fn halt(&self) {
        self.downloads.halt();
    }
}

/// The licence of a model.
#[derive(Debug, Serialize, ToSchema)]
pub struct LocalModelLicense {
    /// Its short name, such as `MIT`: what a download is agreed to with.
    pub name: &'static str,
    /// Where its text is.
    pub url: &'static str,
    /// What it asks of whoever uses the model, in a sentence or two.
    pub about: &'static str,
}

/// Where a model stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LocalModelState {
    /// It is not on this computer.
    Absent,
    /// Its download waits for another one.
    Waiting,
    /// It is being downloaded.
    Downloading,
    /// Its download is there and is being unpacked.
    Unpacking,
    /// It can be used.
    Ready,
    /// A file of it is missing or was changed. Another download puts it right.
    Broken,
    /// Its last download failed; `problem` says why.
    Failed,
}

/// A speech model for this computer.
#[derive(Debug, Serialize, ToSchema)]
pub struct LocalModel {
    /// Its name, as requests write it.
    pub name: &'static str,
    /// Its name for people, with who made it.
    pub title: &'static str,
    /// `stt` or `tts`.
    pub side: &'static str,
    /// What it is good for and what not.
    pub about: &'static str,
    /// Its licence.
    pub license: LocalModelLicense,
    /// The size of its download, in bytes.
    pub download_bytes: u64,
    /// The room its files take, in bytes.
    pub disk_bytes: u64,
    /// The memory it takes while it is loaded, in bytes, where that was
    /// measured.
    pub memory_bytes: Option<u64>,
    /// Where it stands.
    pub state: LocalModelState,
    /// How much of its download is here, in bytes: also after one that broke
    /// off, and the next one goes on from there. 0 once it is unpacked.
    pub received_bytes: u64,
    /// Why its last download failed.
    pub problem: Option<String>,
}

/// The speech models for this computer.
#[derive(Debug, Serialize, ToSchema)]
pub struct LocalModelList {
    /// Whether this speakmux was built with speech on this computer. Without
    /// it no model can be downloaded.
    pub built_in: bool,
    /// The folder of the models.
    pub folder: String,
    /// The room left on its disk, in bytes, when the system says it.
    pub free_bytes: Option<u64>,
    /// The models, those for speech to text first.
    pub models: Vec<LocalModel>,
}

/// The yes to a download.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalModelDownload {
    /// The name of the licence of the model, which was shown and agreed to.
    pub license: String,
}

/// The speech models for this computer, and how far their downloads are.
#[utoipa::path(
    get,
    path = "/local-models",
    tag = "local",
    responses((status = 200, description = "The models", body = LocalModelList))
)]
pub(crate) async fn list_models(
    State(state): State<AppState>,
) -> Result<Json<LocalModelList>, AdminError> {
    let admin = admin_of(&state)?;
    let shelf = shelf(state.config(), admin);
    let LocalModels {
        downloads, library, ..
    } = admin.local_models().clone();
    // A look at the disk, which may be a slow one.
    let list = spawn_blocking(move || LocalModelList {
        built_in: library.is_some(),
        folder: shelf.folder().display().to_string(),
        free_bytes: shelf.free_bytes(),
        models: downloads
            .models()
            .iter()
            .map(|model| item(model, downloads.standing(&shelf, model)))
            .collect(),
    });
    list.await.map(Json).map_err(|_| AdminError::Files)
}

/// Starts the download of a model, or does nothing while it runs or when the
/// model is there. The list says how far it is.
#[utoipa::path(
    post,
    path = "/local-models/{name}/download",
    tag = "local",
    params(("name" = String, Path, description = "The name of the model")),
    request_body = LocalModelDownload,
    responses(
        (status = 202, description = "The download runs"),
        (status = 404, description = "speakmux offers no such model (`not_found`)"),
        (status = 409, description = "`license` is not the licence of the model (`license_not_agreed`), or this speakmux has no speech on this computer (`no_local_speech`)"),
    )
)]
pub(crate) async fn download_model(
    State(state): State<AppState>,
    Path(name): Path<String>,
    body: Result<Json<LocalModelDownload>, JsonRejection>,
) -> Result<StatusCode, AdminError> {
    let admin = admin_of(&state)?;
    let LocalModels {
        downloads, library, ..
    } = admin.local_models();
    let model = downloads.model(&name).ok_or(AdminError::NoSuchModel)?;
    if library.is_none() {
        return Err(AdminError::NoLocalSpeech);
    }
    let Json(agreed) = body.map_err(|_| AdminError::InvalidRequest)?;
    if agreed.license != model.license.name {
        return Err(AdminError::LicenseNotAgreed);
    }
    start(&state, downloads, &shelf(state.config(), admin), model)?;
    Ok(StatusCode::ACCEPTED)
}

/// Removes a model, or stops its download and deletes what came of it. Does
/// nothing when there is neither.
#[utoipa::path(
    delete,
    path = "/local-models/{name}",
    tag = "local",
    params(("name" = String, Path, description = "The name of the model")),
    responses(
        (status = 204, description = "It is not on this computer any more"),
        (status = 404, description = "speakmux offers no such model (`not_found`)"),
        (status = 500, description = "A file could not be deleted (`model_files_failed`)"),
    )
)]
pub(crate) async fn remove_model(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<StatusCode, AdminError> {
    let admin = admin_of(&state)?;
    let downloads = &admin.local_models().downloads;
    let model = downloads.model(&name).ok_or(AdminError::NoSuchModel)?;
    if let Some(host) = &admin.local_models().host {
        // Its process holds the files open, which Windows does not delete.
        host.let_go(model.name).await;
    }
    downloads
        .remove(&shelf(state.config(), admin), model)
        .await
        .map_err(|error| AdminError::ModelFiles(error.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

/// `providers` with the entries of `config` that run on this computer served
/// by the models of `admin`.
pub(crate) fn run(providers: Providers, config: &Config, admin: &Admin) -> Providers {
    let LocalModels {
        downloads, host, ..
    } = admin.local_models();
    let Some(host) = host else {
        return providers;
    };
    let speech = Speech {
        host: host.clone(),
        models: downloads.models(),
        shelf: shelf(config, admin),
    };
    local::run_with(providers, config, &speech)
}

fn admin_of(state: &AppState) -> Result<&Admin, AdminError> {
    state.admin().ok_or(AdminError::NotFound)
}

/// The folder of the models: `models_dir` of `[local]`, which, when relative,
/// starts at the folder of the configuration file.
fn shelf(config: &Config, admin: &Admin) -> Shelf {
    let folder = admin
        .config_path()
        .map_or(FilePath::new(""), |path| folder_of(path));
    Shelf::new(folder.join(&config.local.models_dir))
}

/// Starts the download of `model` to `shelf`. Every download gets its HTTP
/// client here: the one of `[network]`, because no provider's proxy is meant
/// for it.
fn start(
    state: &AppState,
    downloads: &Downloads,
    shelf: &Shelf,
    model: &'static Model,
) -> Result<(), AdminError> {
    let route = state.config().route_to(None);
    let Some(client) = state.clients().get(route) else {
        // A configuration has the client of every proxy it names.
        tracing::error!("the proxy of `[network]` has no client");
        return Err(AdminError::ModelFiles(
            "the proxy of `[network]` cannot be used; the log says why".to_owned(),
        ));
    };
    downloads.start(shelf, model, client.clone());
    Ok(())
}

/// `model` as the page shows it.
fn item(model: &'static Model, standing: Standing) -> LocalModel {
    use LocalModelState as S;
    let (state, received_bytes, problem) = match standing {
        Standing::Absent { begun } => (S::Absent, begun, None),
        Standing::Waiting => (S::Waiting, 0, None),
        Standing::Downloading { received } => (S::Downloading, received, None),
        Standing::Unpacking => (S::Unpacking, model.download_bytes(), None),
        Standing::Ready => (S::Ready, 0, None),
        Standing::Broken => (S::Broken, 0, None),
        Standing::Failed { reason, begun } => (S::Failed, begun, Some(reason)),
    };
    LocalModel {
        name: model.name,
        title: model.title,
        side: match model.side {
            Side::Stt => "stt",
            Side::Tts => "tts",
        },
        about: model.about,
        license: LocalModelLicense {
            name: model.license.name,
            url: model.license.url,
            about: model.license.about,
        },
        download_bytes: model.download_bytes(),
        disk_bytes: model.disk_bytes(),
        memory_bytes: model.memory_bytes,
        state,
        received_bytes,
        problem,
    }
}
