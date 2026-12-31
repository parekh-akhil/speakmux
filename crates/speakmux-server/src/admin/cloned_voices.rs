//! Voices made from a recording of someone: made, listed and deleted on the
//! web page ([`speakmux_providers::cloned`]).
//!
//! A voice is made only when the request says that the speaker agreed. The
//! recording goes to the provider and is not kept; what the provider gives
//! for it is kept in the store, and is in no answer and no log line.

use std::time::Duration;

use axum::Json;
use axum::extract::multipart::MultipartRejection;
use axum::extract::rejection::PathRejection;
use axum::extract::{Multipart, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use speakmux_core::config::Config;
use speakmux_core::routing::chain::Providers;
use speakmux_core::speech::{AudioFormat, AudioInput, Cloning, ErrorKind, wav_duration};
use speakmux_providers::cloned::{ClonedVoices, cloning, speak_with};
use speakmux_store::{ClonedVoice, NewClonedVoice, Store, StoreError, VoiceChange};
use tokio::time::{Instant, timeout_at};
use utoipa::ToSchema;

use super::access_keys::valid_name;
use super::session::blocking;
use super::{Admin, AdminError};
use crate::app::AppState;
use crate::error::ApiError;
use crate::models::unix_now;
use crate::stt::form::{self, File};

const NAME: &str = "name";
const SERVICE: &str = "service";
const SPEAKER_AGREED: &str = "speaker_agreed";

/// A voice made from a recording. What the provider speaks with is not shown.
#[derive(Debug, Serialize, ToSchema)]
pub struct ClonedVoiceItem {
    /// Its number.
    pub id: i64,
    /// Its name: what a request names as its `voice`.
    pub name: String,
    /// The service that made it, and the only one that speaks with it.
    pub service: String,
    /// The model that speaks with it, as a request names it. `null` when the
    /// service is not in the settings any more.
    pub model: Option<String>,
    /// When it was made, in seconds since 1970.
    pub created_at: u64,
}

/// A service that makes a voice from a recording.
#[derive(Debug, Serialize, ToSchema)]
pub struct CloningService {
    /// Its name in the settings.
    pub name: String,
    /// The model that speaks with its voices, as a request names it.
    pub model: String,
    /// The shortest recording it takes, in seconds.
    pub min_seconds: u64,
    /// The longest recording it takes, in seconds.
    pub max_seconds: u64,
    /// The formats of a recording it takes, by their file extension.
    pub formats: Vec<&'static str>,
}

/// The voices made from a recording, and who can make one.
#[derive(Debug, Serialize, ToSchema)]
pub struct ClonedVoiceList {
    /// The services of the settings that make a voice from a recording. Empty
    /// when none of them does.
    pub services: Vec<CloningService>,
    /// The voices, the earliest made first.
    pub voices: Vec<ClonedVoiceItem>,
}

/// The form that makes a voice.
#[derive(ToSchema)]
#[allow(
    dead_code,
    reason = "it describes the form, which is read field by field"
)]
pub(crate) struct VoiceToMake {
    /// The name of the voice: 1 to 60 characters, unique for the service
    /// without regard to case.
    name: String,
    /// The service that makes it. May be left out when only one can.
    service: Option<String>,
    /// `true`: the person in the recording agreed to this. Without it nothing
    /// is sent to the service.
    speaker_agreed: bool,
    /// The recording: one person speaking.
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

/// The voices made from a recording, and the services that can make one.
#[utoipa::path(
    get,
    path = "/cloned-voices",
    tag = "voices",
    responses((status = 200, description = "The voices", body = ClonedVoiceList))
)]
pub(crate) async fn cloned_voices(
    State(state): State<AppState>,
) -> Result<Json<ClonedVoiceList>, AdminError> {
    let voices = blocking(admin_of(&state)?, Store::cloned_voices).await?;
    let able = able(&state);
    Ok(Json(ClonedVoiceList {
        services: able
            .map(|(name, cloning)| CloningService {
                name: name.to_owned(),
                model: format!("{name}/{}", cloning.model),
                min_seconds: cloning.shortest.as_secs(),
                max_seconds: cloning.longest.as_secs(),
                formats: cloning.formats.iter().map(AudioFormat::extension).collect(),
            })
            .collect(),
        voices: voices
            .into_iter()
            .map(|voice| item(&state, voice))
            .collect(),
    }))
}

/// Makes a voice from a recording. The recording goes to the service, which
/// may charge for it, and is not kept.
#[utoipa::path(
    post,
    path = "/cloned-voices",
    tag = "voices",
    request_body(content = VoiceToMake, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "The voice, which requests may name from now on", body = ClonedVoiceItem),
        (status = 400, description = "The form cannot be read (`invalid_request`), the name is empty, too long or has a control character (`invalid_name`), or the service does not take the recording: its format (`unsupported_format`) or its length (`clip_length`)"),
        (status = 409, description = "`speaker_agreed` is not `true` (`speaker_not_agreed`), another voice of the service has the name (`name_taken`), or there are 100 voices (`too_many_voices`)"),
        (status = 422, description = "The service makes no voice from a recording, or none does (`no_cloning`)"),
        (status = 502, description = "The service made no voice; the message says why (`cloning_failed`)"),
    )
)]
pub(crate) async fn clone_voice(
    State(state): State<AppState>,
    form: Result<Multipart, MultipartRejection>,
) -> Result<Response, Refused> {
    let form = Form::read(form).await?;
    let admin = admin_of(&state)?;
    if form.speaker_agreed.as_deref() != Some("true") {
        return Err(AdminError::SpeakerNotAgreed.into());
    }
    let name = valid_name(form.name.as_deref().unwrap_or_default())?;
    let (service, cloning) = chosen(&state, form.service.as_deref())?;
    let sample = form::audio(form.file)?;
    fits(&sample, &cloning, &service)?;
    // Asked before the call, which may cost something, and again after it.
    let place = (service.clone(), name.clone());
    let refusal = blocking(admin, move |store| {
        store.no_room_for_voice(&place.0, &place.1)
    });
    if let Some(refusal) = refusal.await? {
        done(refusal)?;
    }
    let print = make_with_any_key(&state, &service, sample).await?;
    let kept = blocking(admin, move |store| {
        store.keep_cloned_voice(NewClonedVoice {
            service: &service,
            name: &name,
            print: &print,
            now: unix_now(),
        })
    });
    let voice = done(kept.await?)?;
    refresh(admin).await?;
    tracing::info!(voice = voice.id, service = %voice.service, "a voice was made from a recording");
    Ok((StatusCode::CREATED, Json(item(&state, voice))).into_response())
}

/// Deletes a voice: a request that names it is refused from the next one on,
/// and what the service gave for it is gone from this computer.
#[utoipa::path(
    delete,
    path = "/cloned-voices/{id}",
    tag = "voices",
    params(("id" = i64, Path, description = "The number of the voice")),
    responses(
        (status = 204, description = "It is deleted"),
        (status = 404, description = "No voice has this number (`not_found`)"),
    )
)]
pub(crate) async fn delete_cloned_voice(
    State(state): State<AppState>,
    id: Result<Path<i64>, PathRejection>,
) -> Result<StatusCode, AdminError> {
    let Path(id) = id.map_err(|_| AdminError::NoSuchVoice)?;
    let admin = admin_of(&state)?;
    if !blocking(admin, move |store| store.delete_cloned_voice(id)).await? {
        return Err(AdminError::NoSuchVoice);
    }
    refresh(admin).await?;
    tracing::info!(voice = id, "a voice made from a recording was deleted");
    Ok(StatusCode::NO_CONTENT)
}

/// `providers` with the entries of `config` that make voices from a recording
/// speaking with those of `admin`.
pub(crate) fn run(providers: Providers, config: &Config, admin: &Admin) -> Providers {
    speak_with(providers, config, admin.cloned_voices())
}

/// The voices that `store` keeps, for requests to speak with.
///
/// # Errors
///
/// Returns [`StoreError::Sqlite`] when the store cannot be read.
pub(super) fn load(store: &Store) -> Result<ClonedVoices, StoreError> {
    let voices = ClonedVoices::default();
    voices.replace(kept(store)?);
    Ok(voices)
}

/// Reads the voices again, so that a change counts from the next request on.
async fn refresh(admin: &Admin) -> Result<(), AdminError> {
    let voices = admin.cloned_voices().clone();
    blocking(admin, move |store| {
        voices.replace(kept(store)?);
        Ok(())
    })
    .await
}

/// Each voice of `store` as its service, its name and what the service gave.
fn kept(store: &Store) -> Result<Vec<(String, String, String)>, StoreError> {
    let voices = store.cloned_voices()?.into_iter();
    Ok(voices
        .map(|voice| (voice.service, voice.name, voice.print))
        .collect())
}

/// The services of the settings that make a voice from a recording.
fn able(state: &AppState) -> impl Iterator<Item = (&str, Cloning)> {
    let names = state.config().providers.keys();
    names.filter_map(|name| Some((name.as_str(), cloning(state.providers(), name)?)))
}

/// The service `named` in the form, or the only one that can.
fn chosen(state: &AppState, named: Option<&str>) -> Result<(String, Cloning), AdminError> {
    let named = named.filter(|name| !name.is_empty());
    let mut able = able(state).filter(|(name, _)| named.is_none_or(|named| *name == named));
    match (able.next(), able.next()) {
        (Some((name, cloning)), None) => Ok((name.to_owned(), cloning)),
        (Some(_), Some(_)) => Err(AdminError::NoCloning(
            "more than one service makes voices; name one as `service`",
        )),
        (None, _) if named.is_some() => Err(AdminError::NoCloning(
            "this service makes no voice from a recording, or is not in the settings",
        )),
        (None, _) => Err(AdminError::NoCloning(
            "no service in the settings makes a voice from a recording; add Gnani",
        )),
    }
}

/// Checks that `service` takes `sample`. The length is read of a WAV file
/// only; of another one the service is the judge.
fn fits(sample: &AudioInput, cloning: &Cloning, service: &str) -> Result<(), AdminError> {
    if !cloning.formats.contains(&sample.format) {
        let formats: Vec<_> = cloning
            .formats
            .iter()
            .map(|format| format.extension().to_uppercase())
            .collect();
        return Err(AdminError::ClipFormat(format!(
            "{service} takes a recording as {} only",
            formats.join(" or ")
        )));
    }
    if sample.format != AudioFormat::Wav {
        return Ok(());
    }
    let (shortest, longest) = (cloning.shortest.as_secs(), cloning.longest.as_secs());
    let takes = format!("{service} takes {shortest} to {longest} seconds");
    match wav_duration(&sample.bytes) {
        Some(length) if (cloning.shortest..=cloning.longest).contains(&length) => Ok(()),
        Some(length) => Err(AdminError::ClipLength(format!(
            "the recording is {:.1} seconds long, and {takes}",
            length.as_secs_f64()
        ))),
        None => Err(AdminError::ClipLength(format!(
            "the length of the recording could not be read from its WAV header, and {takes}"
        ))),
    }
}

/// What `service` gives for `sample`, asked with each of its keys in turn
/// while one is refused or out of quota, all within the time of a request
/// that names a model directly.
async fn make_with_any_key(
    state: &AppState,
    service: &str,
    sample: AudioInput,
) -> Result<String, AdminError> {
    let time: Duration = state.server().direct_deadline();
    let until = Instant::now() + time;
    let mut failed = String::from("no key of the service can be used");
    let providers = (0..).map_while(|place| state.providers().provider(service, place));
    for provider in providers.filter_map(|provider| provider.tts.as_ref()) {
        let Ok(made) = timeout_at(until, provider.clone_voice(sample.clone())).await else {
            failed = "the service did not answer in time".to_owned();
            break;
        };
        match made {
            Ok(print) => return Ok(print),
            Err(error) => {
                error.message().clone_into(&mut failed);
                if !matches!(error.kind(), ErrorKind::Auth | ErrorKind::Quota) {
                    break;
                }
            }
        }
    }
    tracing::warn!(service, reason = %failed, "no voice was made from a recording");
    Err(AdminError::CloningFailed(format!("{service}: {failed}")))
}

/// The voice that was kept, or the error of one that was not.
fn done(change: VoiceChange) -> Result<ClonedVoice, AdminError> {
    match change {
        VoiceChange::Done(voice) => Ok(voice),
        VoiceChange::NameTaken => Err(AdminError::VoiceNameTaken),
        VoiceChange::TooMany => Err(AdminError::TooManyVoices),
    }
}

/// `voice` as the page shows it.
fn item(state: &AppState, voice: ClonedVoice) -> ClonedVoiceItem {
    let cloning = cloning(state.providers(), &voice.service);
    ClonedVoiceItem {
        id: voice.id,
        model: cloning.map(|cloning| format!("{}/{}", voice.service, cloning.model)),
        name: voice.name,
        service: voice.service,
        created_at: voice.created_at,
    }
}

fn admin_of(state: &AppState) -> Result<&Admin, AdminError> {
    state.admin().ok_or(AdminError::NotFound)
}

/// The form of [`clone_voice`], as it came.
#[derive(Default)]
struct Form {
    name: Option<String>,
    service: Option<String>,
    speaker_agreed: Option<String>,
    file: Option<File>,
}

impl Form {
    async fn read(form: Result<Multipart, MultipartRejection>) -> Result<Self, ApiError> {
        let mut fields = form::multipart(form)?;
        let mut form = Self::default();
        while let Some(field) = fields.next_field().await.map_err(form::unreadable)? {
            match field.name().unwrap_or_default() {
                NAME => form::once(&mut form.name, field, NAME).await?,
                SERVICE => form::once(&mut form.service, field, SERVICE).await?,
                SPEAKER_AGREED => {
                    form::once(&mut form.speaker_agreed, field, SPEAKER_AGREED).await?;
                }
                form::FILE => form.file = Some(form::file(field, form.file.is_some()).await?),
                _ => {}
            }
        }
        Ok(form)
    }
}

/// Why no voice was made: a form that cannot be read, answered as a
/// transcription answers one, or any other reason.
pub(crate) enum Refused {
    /// The form.
    Form(ApiError),
    /// The rest.
    Other(AdminError),
}

impl From<ApiError> for Refused {
    fn from(error: ApiError) -> Self {
        Self::Form(error)
    }
}

impl From<AdminError> for Refused {
    fn from(error: AdminError) -> Self {
        Self::Other(error)
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        match self {
            Self::Form(error) => error.into_response(),
            Self::Other(error) => error.into_response(),
        }
    }
}
