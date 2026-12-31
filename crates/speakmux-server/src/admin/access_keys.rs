//! Access keys for apps: made, listed, renamed, turned off and on, and
//! deleted on the web page ([`crate::access`]).
//!
//! The key itself is in one answer only, the one that makes it. Every
//! other answer, and every log line, names a key by its number, its name
//! and its last four characters.

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use speakmux_store::{AccessKey, KeyChange, NewAccessKey};
use utoipa::ToSchema;

use super::session::blocking;
use super::{Admin, AdminError};
use crate::access::{self, AccessKeys};
use crate::app::AppState;
use crate::models::unix_now;

/// The most characters of the name of an access key.
pub const MAX_KEY_NAME_CHARS: usize = 60;

/// An access key as the page shows it: never the key.
#[derive(Debug, Serialize, ToSchema)]
pub struct AccessKeyItem {
    /// Its number.
    pub id: i64,
    /// The name of the app it is for.
    pub name: String,
    /// The last four characters of the key.
    pub last_four: String,
    /// When it was made, in seconds since 1970.
    pub created_at: u64,
    /// When a request last used it, to the minute.
    pub last_used_at: Option<u64>,
    /// Whether a request may use it.
    pub on: bool,
    /// Whether a request with it may call a provider's own API, where the
    /// service has that on.
    pub pass_through: bool,
}

/// The access keys, and how the gateway asks apps for a key.
#[derive(Debug, Serialize, ToSchema)]
pub struct AccessKeyList {
    /// Whether apps need a key: `enabled` in `[server.auth]`. While it is
    /// off, any app on this computer is served without one.
    pub required: bool,
    /// Whether keys may stop being required: only while `listen` is a
    /// loopback address.
    pub may_turn_off: bool,
    /// The keys of `[server.auth]`, as the file writes them (`env:NAME` or
    /// `secret:NAME`): they keep working, and are changed in the file.
    pub file_keys: Vec<String>,
    /// The access keys, the earliest made first.
    pub keys: Vec<AccessKeyItem>,
}

/// A key to make.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyToMake {
    /// The name of the app it is for: 1 to 60 characters, unique without
    /// regard to case.
    pub name: String,
}

/// A key just made: the only answer that holds the key.
#[derive(Debug, Serialize, ToSchema)]
pub struct MadeKey {
    /// The key, as made.
    pub key: AccessKeyItem,
    /// The key itself. It is not kept and is never shown again.
    pub secret: String,
}

/// A change of a key: its name, whether it is on, what it may call, or more
/// than one of these.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyEdit {
    /// The new name.
    pub name: Option<String>,
    /// Whether a request may use it.
    pub on: Option<bool>,
    /// Whether a request with it may call a provider's own API.
    pub pass_through: Option<bool>,
}

/// The access keys, and how the gateway asks apps for a key.
#[utoipa::path(
    get,
    path = "/access-keys",
    tag = "access",
    responses((status = 200, description = "The access keys", body = AccessKeyList))
)]
pub(crate) async fn list(State(state): State<AppState>) -> Result<Json<AccessKeyList>, AdminError> {
    let admin = admin_of(&state)?;
    let keys = blocking(admin, |store| store.access_keys()).await?;
    let auth = &state.config().server.auth;
    Ok(Json(AccessKeyList {
        required: auth.enabled,
        may_turn_off: state.server().listen.is_loopback(),
        file_keys: auth.keys.iter().map(ToString::to_string).collect(),
        keys: keys.into_iter().map(item).collect(),
    }))
}

/// Makes a key for an app, on. The answer holds the key, once.
#[utoipa::path(
    post,
    path = "/access-keys",
    tag = "access",
    request_body = KeyToMake,
    responses(
        (status = 201, description = "The key, shown once", body = MadeKey),
        (status = 400, description = "The name is empty, too long or has a control character (`invalid_name`)"),
        (status = 409, description = "Another key has the name (`name_taken`), or there are 100 keys (`too_many_keys`)"),
    )
)]
pub(crate) async fn make(
    State(state): State<AppState>,
    body: Result<Json<KeyToMake>, JsonRejection>,
) -> Result<Response, AdminError> {
    let Json(body) = body.map_err(|_| AdminError::InvalidRequest)?;
    let name = valid_name(&body.name)?;
    let admin = admin_of(&state)?;
    let secret = access::new_key().ok_or(AdminError::Store)?;
    let hash = access::hash(&secret);
    let last_four = access::last_four(&secret);
    let change = blocking(admin, move |store| {
        store.create_access_key(NewAccessKey {
            name: &name,
            hash: &hash,
            last_four: &last_four,
            now: unix_now(),
        })
    })
    .await?;
    let key = done(change)?;
    refresh(admin).await?;
    tracing::info!(key = key.id, "an access key was made");
    let made = MadeKey {
        key: item(key),
        secret,
    };
    Ok((StatusCode::CREATED, Json(made)).into_response())
}

/// Renames a key, turns it off or on, or says whether it may call a
/// provider's own API, or more than one of these. It counts from the next
/// request on.
#[utoipa::path(
    patch,
    path = "/access-keys/{id}",
    tag = "access",
    params(("id" = i64, Path, description = "The number of the key")),
    request_body = KeyEdit,
    responses(
        (status = 200, description = "The key as it is now", body = AccessKeyItem),
        (status = 400, description = "The name is empty, too long or has a control character (`invalid_name`)"),
        (status = 404, description = "No key has this number"),
        (status = 409, description = "Another key has the name (`name_taken`)"),
    )
)]
pub(crate) async fn edit(
    State(state): State<AppState>,
    id: Result<Path<i64>, PathRejection>,
    body: Result<Json<KeyEdit>, JsonRejection>,
) -> Result<Json<AccessKeyItem>, AdminError> {
    let Path(id) = id.map_err(|_| AdminError::NoSuchKey)?;
    let Json(body) = body.map_err(|_| AdminError::InvalidRequest)?;
    if body.name.is_none() && body.on.is_none() && body.pass_through.is_none() {
        return Err(AdminError::InvalidRequest);
    }
    let name = body.name.as_deref().map(valid_name).transpose()?;
    let admin = admin_of(&state)?;
    let (on, pass_through) = (body.on, body.pass_through);
    let key = blocking(admin, move |store| {
        if let Some(name) = &name {
            match store.rename_access_key(id, name)? {
                KeyChange::Done(_) => {}
                other => return Ok(Err(other)),
            }
        }
        if let Some(on) = on {
            store.switch_access_key(id, on)?;
        }
        if let Some(pass_through) = pass_through {
            store.let_access_key_pass(id, pass_through)?;
        }
        let key = store.access_keys()?.into_iter().find(|key| key.id == id);
        Ok(Ok(key))
    })
    .await?;
    let key = match key {
        Ok(Some(key)) => key,
        Ok(None) => return Err(AdminError::NoSuchKey),
        Err(change) => done(change)?,
    };
    refresh(admin).await?;
    tracing::info!(
        key = key.id,
        on = key.on,
        pass_through = key.pass_through,
        "an access key was changed"
    );
    Ok(Json(item(key)))
}

/// Deletes a key. The requests it made keep the name it had.
#[utoipa::path(
    delete,
    path = "/access-keys/{id}",
    tag = "access",
    params(("id" = i64, Path, description = "The number of the key")),
    responses(
        (status = 204, description = "The key is deleted"),
        (status = 404, description = "No key has this number"),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    id: Result<Path<i64>, PathRejection>,
) -> Result<StatusCode, AdminError> {
    let Path(id) = id.map_err(|_| AdminError::NoSuchKey)?;
    let admin = admin_of(&state)?;
    let deleted = blocking(admin, move |store| store.delete_access_key(id)).await?;
    if !deleted {
        return Err(AdminError::NoSuchKey);
    }
    refresh(admin).await?;
    tracing::info!(key = id, "an access key was deleted");
    Ok(StatusCode::NO_CONTENT)
}

/// `name` without the spaces around it, when it is a name a key may have.
pub(super) fn valid_name(name: &str) -> Result<String, AdminError> {
    let name = name.trim();
    let chars = name.chars().count();
    let fits = (1..=MAX_KEY_NAME_CHARS).contains(&chars) && !name.chars().any(char::is_control);
    fits.then(|| name.to_owned()).ok_or(AdminError::KeyName)
}

/// The key of a change that was made, or the error of one that was not.
fn done(change: KeyChange) -> Result<AccessKey, AdminError> {
    match change {
        KeyChange::Done(key) => Ok(key),
        KeyChange::NameTaken => Err(AdminError::KeyNameTaken),
        KeyChange::TooMany => Err(AdminError::TooManyKeys),
        KeyChange::NotFound => Err(AdminError::NoSuchKey),
    }
}

/// Reads the keys that are on again, so that a change counts from the next
/// request on.
async fn refresh(admin: &Admin) -> Result<(), AdminError> {
    let keys: AccessKeys = admin.access_keys().clone();
    blocking(admin, move |_| keys.refresh()).await
}

/// The admin of `state`, which every route here has.
fn admin_of(state: &AppState) -> Result<&Admin, AdminError> {
    state.admin().ok_or(AdminError::NotFound)
}

/// A key as the page shows it.
fn item(key: AccessKey) -> AccessKeyItem {
    AccessKeyItem {
        id: key.id,
        name: key.name,
        last_four: key.last_four,
        created_at: key.created_at,
        last_used_at: key.last_used_at,
        on: key.on,
        pass_through: key.pass_through,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_trimmed_and_held_to_its_length_without_control_characters() {
        assert_eq!(
            valid_name("  Kitchen radio "),
            Ok("Kitchen radio".to_owned())
        );
        assert_eq!(valid_name(&"a".repeat(60)), Ok("a".repeat(60)));
        for refused in ["", "   ", "line\nbreak", "tab\there", &"a".repeat(61)] {
            assert_eq!(valid_name(refused), Err(AdminError::KeyName), "{refused:?}");
        }
        assert_eq!(valid_name("ગુજરાતી"), Ok("ગુજરાતી".to_owned()));
    }
}
