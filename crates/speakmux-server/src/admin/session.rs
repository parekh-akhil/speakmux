//! The session cookie: how a session starts, is found and ends.
//!
//! The cookie holds a random 256-bit identifier as hexadecimal text; the
//! store keeps its SHA-256 only. It is `HttpOnly`, so no script reads it,
//! `SameSite=Strict`, so no other site's page sends it, and `Secure` when
//! the admin API answers other computers, which reach it over HTTPS.

use axum::http::{HeaderMap, HeaderValue, header};
use speakmux_store::{Session, Store};

use super::secret::{self, SESSION_ID_BYTES};
use super::state::SESSION_LIMITS;
use super::{Admin, AdminError};
use crate::app::AppState;
use crate::models::unix_now;

/// The name of the session cookie.
pub const COOKIE: &str = "speakmux_session";

/// The session of the request, when its cookie names one that is running;
/// using it marks it as used.
pub(crate) async fn current(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<Session>, AdminError> {
    let (Some(admin), Some(id)) = (state.admin(), cookie(headers)) else {
        return Ok(None);
    };
    let hash = secret::hash(&id);
    blocking(admin, move |store| {
        store.session(&hash, unix_now(), SESSION_LIMITS)
    })
    .await
}

/// Starts a session and gives the `Set-Cookie` value that holds it. Old
/// sessions past a limit are deleted first.
pub(crate) async fn start(admin: &Admin) -> Result<HeaderValue, AdminError> {
    let id = secret::session_id().ok_or(AdminError::Store)?;
    let hash = secret::hash(&id);
    blocking(admin, move |store| {
        let now = unix_now();
        store.prune_sessions(now, SESSION_LIMITS)?;
        store.create_session(&hash, now)
    })
    .await?;
    set_cookie(&id, SESSION_LIMITS.absolute, admin.allow_remote())
}

/// Ends the session of the request, if it has one, and gives the
/// `Set-Cookie` value that removes the cookie.
pub(crate) async fn end(admin: &Admin, headers: &HeaderMap) -> Result<HeaderValue, AdminError> {
    if let Some(id) = cookie(headers) {
        let hash = secret::hash(&id);
        blocking(admin, move |store| store.delete_session(&hash)).await?;
    }
    set_cookie("", 0, admin.allow_remote())
}

/// Runs `call` with the store on a blocking thread. A store that fails is
/// logged here, without what it held, and answered as [`AdminError::Store`].
pub(crate) async fn blocking<T: Send + 'static>(
    admin: &Admin,
    call: impl FnOnce(&Store) -> Result<T, speakmux_store::StoreError> + Send + 'static,
) -> Result<T, AdminError> {
    let store = admin.store();
    let done = tokio::task::spawn_blocking(move || call(&store)).await;
    match done {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            tracing::error!(%error, "the store failed");
            Err(AdminError::Store)
        }
        Err(error) => {
            tracing::error!(%error, "a call to the store did not finish");
            Err(AdminError::Store)
        }
    }
}

/// The session identifier the request's cookie holds, when it has exactly
/// one cookie of that name with a value of the right shape.
fn cookie(headers: &HeaderMap) -> Option<String> {
    let mut found = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value);
    let id = found.next()?;
    (found.next().is_none() && secret::is_hex(id, SESSION_ID_BYTES)).then(|| id.to_owned())
}

/// The `Set-Cookie` value of the session cookie holding `id` for `max_age`
/// seconds, `Secure` when `secure`.
fn set_cookie(id: &str, max_age: u64, secure: bool) -> Result<HeaderValue, AdminError> {
    let secure = if secure { "; Secure" } else { "" };
    let value =
        format!("{COOKIE}={id}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict{secure}");
    HeaderValue::from_str(&value).map_err(|_| AdminError::Store)
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn the_cookie_is_read_only_when_it_is_one_identifier_of_the_right_shape() {
        let id = "a".repeat(64);
        let with = |value: String| {
            let mut headers = HeaderMap::new();
            headers.append(
                header::COOKIE,
                HeaderValue::from_str(&value).unwrap_or(HeaderValue::from_static("")),
            );
            headers
        };
        assert_eq!(
            cookie(&with(format!("theme=dark; {COOKIE}={id}"))),
            Some(id.clone())
        );
        assert_eq!(cookie(&with(format!("{COOKIE}={id}; {COOKIE}={id}"))), None);
        assert_eq!(cookie(&with(format!("{COOKIE}=short"))), None);
        assert_eq!(cookie(&with(format!("{COOKIE}={}", "A".repeat(64)))), None);
        assert_eq!(cookie(&HeaderMap::new()), None);
    }

    #[test]
    fn the_cookie_is_http_only_strict_and_secure_when_asked() {
        let plain = set_cookie("ab", 60, false).unwrap_or(HeaderValue::from_static(""));
        assert_eq!(
            plain,
            "speakmux_session=ab; Path=/; Max-Age=60; HttpOnly; SameSite=Strict"
        );
        let secure = set_cookie("ab", 60, true).unwrap_or(HeaderValue::from_static(""));
        assert!(secure.to_str().unwrap_or_default().ends_with("; Secure"));
    }
}
