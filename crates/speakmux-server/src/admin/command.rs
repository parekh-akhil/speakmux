//! What the `speakmux` commands may do with a running gateway, and the key
//! that lets them.
//!
//! A gateway makes a key for the time it runs ([`Admin::take_commands`]) and
//! the program that runs it writes that key to a file only its user can
//! read. A command of the same user sends it as `Authorization: Bearer`, and
//! may then call the whole admin API without a session. The key is taken on
//! the admin API only, and only from this computer, whatever `allow_remote`
//! says. A key that is wrong is refused, whatever cookie comes with it.
//!
//! The checks that protect a browser's cookie from other sites
//! (`X-Speakmux-Request` and the origin) do not apply: a web page cannot
//! read the file, so it cannot send the key.
//!
//! Two endpoints are for commands only, and so are not in the description
//! the web page's types are made from: `POST /stop` and `POST /setup-link`.

use std::net::{IpAddr, SocketAddr};

use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use speakmux_core::config::Listen;

use super::guard::is_loopback;
use super::session::blocking;
use super::{Admin, AdminError, secret, setup_link};
use crate::app::AppState;

/// The start of every key of a run, which tells it from the access key of an
/// app and from what a proxy may send.
pub const COMMAND_KEY_PREFIX: &str = "smxrun_";

/// The endpoint that stops the gateway, under [`super::ADMIN_API`].
pub const STOP: &str = "/stop";

/// The endpoint that gives a new setup link, under [`super::ADMIN_API`].
pub const SETUP_LINK: &str = "/setup-link";

/// What a running gateway knows of the commands: the hash of its key, and
/// the address it listens on.
#[derive(Clone, Copy)]
pub(crate) struct Commands {
    hash: [u8; speakmux_store::SESSION_HASH_BYTES],
    address: SocketAddr,
}

impl Commands {
    /// A new key for a gateway that listens on `address`, and what the
    /// gateway keeps of it. `None` when the system gives no random bytes.
    pub fn new(address: SocketAddr) -> Option<(String, Self)> {
        let key = format!("{COMMAND_KEY_PREFIX}{}", secret::session_id()?);
        let hash = secret::hash(&key);
        Some((key, Self { hash, address }))
    }

    /// The address the gateway listens on.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Whether `key` is the key.
    fn fits(&self, key: &str) -> bool {
        secret::matches(key, &self.hash)
    }

    /// Whether `peer` is this computer. A gateway that listens on one
    /// address of the network is called from that same address by a program
    /// next to it.
    fn is_near(&self, peer: IpAddr) -> bool {
        is_loopback(peer) || peer.to_canonical() == self.address.ip().to_canonical()
    }
}

/// Marks a request that carries the key of the commands.
#[derive(Clone, Copy)]
pub(crate) struct FromCommand;

/// The key of the commands that `headers` carry, right or wrong, or `None`
/// when they carry none: any other `Authorization` is not for this check.
pub(crate) fn key_of(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::AUTHORIZATION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, key)| key.trim())
        .find(|key| key.starts_with(COMMAND_KEY_PREFIX))
}

/// Whether a request from `peer` with the key `key` is a command's.
///
/// # Errors
///
/// [`AdminError::NotLocal`] for another computer, whatever the key, and
/// [`AdminError::WrongCommandKey`] for a key that is not the one of this
/// run.
pub(crate) fn admit(admin: &Admin, peer: Option<IpAddr>, key: &str) -> Result<(), AdminError> {
    let commands = admin.commands().ok_or(AdminError::WrongCommandKey)?;
    if !peer.is_some_and(|peer| commands.is_near(peer)) {
        return Err(AdminError::NotLocal);
    }
    if commands.fits(key) {
        Ok(())
    } else {
        Err(AdminError::WrongCommandKey)
    }
}

/// Refuses a request that is not a command's, a signed-in browser's
/// included.
pub(crate) async fn commands_only(request: Request, next: Next) -> Response {
    if request.extensions().get::<FromCommand>().is_some() {
        next.run(request).await
    } else {
        AdminError::CommandsOnly.into_response()
    }
}

/// Stops the gateway as Ctrl+C does, and answers with how long requests in
/// progress may still take.
pub(crate) async fn stop(State(state): State<AppState>) -> Response {
    let Some(admin) = state.admin() else {
        return AdminError::NotFound.into_response();
    };
    admin.ask_to_stop();
    let grace = state.server().shutdown_grace_ms;
    (
        StatusCode::ACCEPTED,
        Json(json!({ "shutdown_grace_ms": grace })),
    )
        .into_response()
}

/// Gives a new setup link while no admin password is set, in place of the
/// last one, which no longer works; `link` is `null` once one is set.
pub(crate) async fn new_setup_link(State(state): State<AppState>) -> Response {
    let Some((admin, commands)) = state
        .admin()
        .and_then(|admin| Some((admin, admin.commands()?)))
    else {
        return AdminError::NotFound.into_response();
    };
    let set = match blocking(admin, |store| store.password()).await {
        Ok(password) => password.is_some(),
        Err(error) => return error.into_response(),
    };
    let link = if set {
        None
    } else {
        let Some(code) = admin.new_setup_code() else {
            return AdminError::Store.into_response();
        };
        Some(setup_link(&Listen::from(commands.address()), &code))
    };
    Json(json!({ "link": link })).into_response()
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(values: &[&'static str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append(header::AUTHORIZATION, HeaderValue::from_static(value));
        }
        headers
    }

    #[test]
    fn only_a_key_of_a_run_is_read() {
        assert_eq!(
            key_of(&headers(&["Bearer smxrun_ab"])),
            Some("smxrun_ab"),
            "the key"
        );
        assert_eq!(key_of(&headers(&["bearer smxrun_ab"])), Some("smxrun_ab"));
        assert_eq!(
            key_of(&headers(&["Basic YTpi", "Bearer smxrun_ab"])),
            Some("smxrun_ab")
        );
        for other in ["Bearer smx_ab", "Basic smxrun_ab", "smxrun_ab", "Bearer"] {
            assert_eq!(key_of(&headers(&[other])), None, "{other}");
        }
        assert_eq!(key_of(&HeaderMap::new()), None);
    }

    #[test]
    fn a_program_on_this_computer_is_near() {
        let on = |address: &str| {
            let address: SocketAddr = address.parse().unwrap_or(([0, 0, 0, 0], 0).into());
            Commands {
                hash: [0; 32],
                address,
            }
        };
        let peer = |address: &str| address.parse().unwrap_or(IpAddr::from([0, 0, 0, 0]));
        assert!(on("127.0.0.1:80").is_near(peer("127.0.0.1")));
        assert!(on("0.0.0.0:80").is_near(peer("::ffff:127.0.0.1")));
        assert!(on("192.168.1.5:80").is_near(peer("192.168.1.5")));
        assert!(on("192.168.1.5:80").is_near(peer("::ffff:192.168.1.5")));
        assert!(!on("192.168.1.5:80").is_near(peer("192.168.1.6")));
        assert!(!on("127.0.0.1:80").is_near(peer("10.0.0.1")));
    }

    #[test]
    fn a_key_fits_its_own_run_only() {
        let address = SocketAddr::from(([127, 0, 0, 1], 80));
        let made = [Commands::new(address), Commands::new(address)];
        let made: Vec<_> = made.into_iter().flatten().collect();
        assert_eq!(made.len(), 2, "random bytes");
        assert!(made[0].1.fits(&made[0].0));
        assert!(!made[0].1.fits(&made[1].0));
        assert!(!made[0].1.fits(""));
    }
}
