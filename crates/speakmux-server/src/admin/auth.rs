//! Setup, sign-in, sign-out and the state of the session.
//!
//! The first `serve` with no admin password makes a setup code and prints a
//! link with it ([`super::setup_link`]). Whoever opens the link chooses the
//! password, which signs them in. After that, the password signs in. Each
//! failed try counts toward the wait of its address ([`super::slow`]); a
//! password that breaks a rule does not, because nothing was guessed.

use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use tokio::time::Instant;
use utoipa::ToSchema;

use super::guard::peer;
use super::password::{self, weakness};
use super::session::{self, blocking, current};
use super::{Admin, AdminError};
use crate::app::AppState;
use crate::models::unix_now;

/// Whether the admin password is set and whether the request is signed in.
#[derive(Debug, Serialize, ToSchema)]
pub struct SessionState {
    /// Whether an admin password is set. While it is not, the setup link
    /// is the way in.
    pub set_up: bool,
    /// Whether the request carries a running session.
    pub signed_in: bool,
}

/// The setup code of the link and the new admin password.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetUp {
    /// The code from the setup link.
    pub code: String,
    /// The new admin password: 12 to 256 characters.
    pub password: String,
}

/// The admin password.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SignIn {
    /// The admin password.
    pub password: String,
}

/// Says whether the admin password is set and whether the request is
/// signed in.
#[utoipa::path(
    get,
    path = "/session",
    tag = "session",
    responses((status = 200, description = "The state of the session", body = SessionState))
)]
pub(crate) async fn session_state(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SessionState>, AdminError> {
    let admin = admin(&state)?;
    let set_up = blocking(&admin, |store| store.password()).await?.is_some();
    let signed_in = current(&state, &headers).await?.is_some();
    Ok(Json(SessionState { set_up, signed_in }))
}

/// Sets the admin password with the setup code, and signs in.
#[utoipa::path(
    post,
    path = "/setup",
    tag = "session",
    request_body = SetUp,
    responses(
        (status = 204, description = "The password is set and the session started; the answer sets the session cookie"),
        (status = 400, description = "The password breaks a rule (`weak_password`)"),
        (status = 403, description = "The setup code is wrong, used or old (`setup_code_invalid`)"),
        (status = 409, description = "A password is set already (`already_set_up`)"),
        (status = 429, description = "Too many failed tries (`too_many_tries`)"),
    )
)]
pub(crate) async fn set_up(State(state): State<AppState>, request: Request) -> Response {
    let admin = match admin(&state) {
        Ok(admin) => admin,
        Err(error) => return error.into_response(),
    };
    let address = peer(&request);
    let now = Instant::now();
    if let Some(wait) = address.and_then(|address| admin.wait(address, now)) {
        return AdminError::TooManyTries { retry_after: wait }.into_response();
    }
    let Some(SetUp { code, password }) = body(request).await else {
        return AdminError::InvalidRequest.into_response();
    };
    match blocking(&admin, |store| store.password()).await {
        Ok(Some(_)) => return AdminError::AlreadySetUp.into_response(),
        Ok(None) => {}
        Err(error) => return error.into_response(),
    }
    if !admin.setup_code_fits(&code, now) {
        if let Some(address) = address {
            admin.failed(address, Instant::now());
        }
        return AdminError::SetupCodeInvalid.into_response();
    }
    if let Some(rule) = weakness(&password) {
        return AdminError::WeakPassword(rule).into_response();
    }
    let Some(hash) = hashed(password).await else {
        return AdminError::Store.into_response();
    };
    if let Err(error) = blocking(&admin, move |store| store.set_password(&hash, unix_now())).await {
        return error.into_response();
    }
    admin.end_setup();
    tracing::info!("the admin password is set");
    signed_in(&admin, address).await
}

/// Signs in with the admin password.
#[utoipa::path(
    post,
    path = "/sign-in",
    tag = "session",
    request_body = SignIn,
    responses(
        (status = 204, description = "Signed in; the answer sets the session cookie"),
        (status = 401, description = "Not the admin password (`wrong_password`)"),
        (status = 409, description = "No password is set yet (`not_set_up`)"),
        (status = 429, description = "Too many failed tries (`too_many_tries`)"),
    )
)]
pub(crate) async fn sign_in(State(state): State<AppState>, request: Request) -> Response {
    let admin = match admin(&state) {
        Ok(admin) => admin,
        Err(error) => return error.into_response(),
    };
    let address = peer(&request);
    let now = Instant::now();
    if let Some(wait) = address.and_then(|address| admin.wait(address, now)) {
        return AdminError::TooManyTries { retry_after: wait }.into_response();
    }
    let Some(SignIn { password }) = body(request).await else {
        return AdminError::InvalidRequest.into_response();
    };
    let hash = match blocking(&admin, |store| store.password()).await {
        Ok(Some(hash)) => hash,
        Ok(None) => return AdminError::NotSetUp.into_response(),
        Err(error) => return error.into_response(),
    };
    let right = tokio::task::spawn_blocking(move || password::verify(&password, &hash))
        .await
        .unwrap_or(false);
    if !right {
        if let Some(address) = address {
            // Checking a password takes a while, and the wait begins after it.
            admin.failed(address, Instant::now());
        }
        tracing::warn!("a sign-in to the web page failed");
        return AdminError::WrongPassword.into_response();
    }
    signed_in(&admin, address).await
}

/// Signs out: the session ends and its cookie is removed.
#[utoipa::path(
    post,
    path = "/sign-out",
    tag = "session",
    responses((status = 204, description = "Signed out; the answer removes the session cookie"))
)]
pub(crate) async fn sign_out(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let admin = match admin(&state) {
        Ok(admin) => admin,
        Err(error) => return error.into_response(),
    };
    match session::end(&admin, &headers).await {
        Ok(cookie) => (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response(),
        Err(error) => error.into_response(),
    }
}

/// The admin state of `state`. Every route of the admin API has one, so
/// this fails only for a state built without the admin API.
fn admin(state: &AppState) -> Result<Admin, AdminError> {
    state.admin().cloned().ok_or(AdminError::NotFound)
}

/// Starts a session for `address` after a success, and answers 204 with
/// its cookie.
async fn signed_in(admin: &Admin, address: Option<std::net::IpAddr>) -> Response {
    if let Some(address) = address {
        admin.succeeded(address);
    }
    match session::start(admin).await {
        Ok(cookie) => (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response(),
        Err(error) => error.into_response(),
    }
}

/// The JSON body of `request`, at most [`MAX_BODY`] bytes, or `None` when
/// it is not one.
async fn body<T: serde::de::DeserializeOwned>(request: Request) -> Option<T> {
    let bytes = axum::body::to_bytes(request.into_body(), MAX_BODY)
        .await
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// The largest body of a sign-in or a setup, in bytes: far more than a
/// password of 256 characters needs.
const MAX_BODY: usize = 16 * 1024;

/// The hash of `password`, made on a blocking thread, because Argon2 takes
/// a noticeable time on purpose.
async fn hashed(password: String) -> Option<String> {
    tokio::task::spawn_blocking(move || password::hash(&password))
        .await
        .ok()
        .flatten()
}
