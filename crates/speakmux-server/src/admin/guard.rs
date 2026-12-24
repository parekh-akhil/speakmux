//! The checks every request to the admin API passes before its endpoint:
//! where it comes from, whether a change comes from the gateway's own page,
//! and, for most endpoints, a running session.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::command::{self, FromCommand};
use super::session::current;
use super::{Admin, AdminError};
use crate::app::AppState;

/// The header every change must carry with the value `1`. A page of another
/// site cannot add it without the gateway's permission, which it never
/// gives.
pub const REQUEST_HEADER: &str = "x-speakmux-request";

/// Refuses a request from another computer while `allow_remote` is off, and
/// a change that does not come from the gateway's own page. A request with
/// the key of the commands is checked by [`command::admit`] instead, and
/// marked with [`FromCommand`].
pub(crate) async fn guard(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(admin) = state.admin() else {
        return AdminError::NotFound.into_response();
    };
    if let Some(key) = command::key_of(request.headers()) {
        if let Err(error) = command::admit(admin, peer(&request), key) {
            return error.into_response();
        }
        request.extensions_mut().insert(FromCommand);
        return next.run(request).await;
    }
    if let Err(error) = from_a_browser(admin, &request) {
        return error.into_response();
    }
    next.run(request).await
}

/// The checks of a request without the key of the commands.
fn from_a_browser(admin: &Admin, request: &Request) -> Result<(), AdminError> {
    let peer = peer(request);
    if !admin.allow_remote() && !peer.is_some_and(is_loopback) {
        return Err(AdminError::NotLocal);
    }
    let changes = !matches!(*request.method(), Method::GET | Method::HEAD);
    if changes && !from_own_page(request.headers()) {
        return Err(AdminError::ForbiddenOrigin);
    }
    Ok(())
}

/// Refuses a request without a running session that is not a command's.
pub(crate) async fn signed_in(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if request.extensions().get::<FromCommand>().is_some() {
        return next.run(request).await;
    }
    match current(&state, request.headers()).await {
        Ok(Some(_)) => next.run(request).await,
        Ok(None) => AdminError::NotSignedIn.into_response(),
        Err(error) => error.into_response(),
    }
}

/// The address of the computer the request comes from, when the connection
/// gave it.
pub(crate) fn peer(request: &Request) -> Option<IpAddr> {
    let info = request.extensions().get::<ConnectInfo<SocketAddr>>()?;
    Some(info.0.ip())
}

/// Whether `address` is this computer, an IPv4 address written as IPv6
/// included.
pub(crate) fn is_loopback(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => {
            v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
    }
}

/// Whether a change comes from the gateway's own page: it carries
/// [`REQUEST_HEADER`] with the value `1`, and the browser says it is from
/// the same origin (`Sec-Fetch-Site: same-origin`), or, from a browser that
/// does not send that header, its `Origin` names the host it was sent to.
fn from_own_page(headers: &HeaderMap) -> bool {
    let one = |name: &str| {
        let mut values = headers.get_all(name).iter();
        match (values.next(), values.next()) {
            (Some(value), None) => value.to_str().ok(),
            _ => None,
        }
    };
    if one(REQUEST_HEADER) != Some("1") {
        return false;
    }
    if let Some(site) = one("sec-fetch-site") {
        return site.eq_ignore_ascii_case("same-origin");
    }
    let (Some(origin), Some(host)) = (one(header::ORIGIN.as_str()), one(header::HOST.as_str()))
    else {
        return false;
    };
    let authority = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    authority.is_some_and(|authority| authority.eq_ignore_ascii_case(host))
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.append(*name, HeaderValue::from_static(value));
        }
        headers
    }

    #[test]
    fn a_change_from_the_own_page_carries_the_header_and_the_same_origin() {
        let own = [
            &[(REQUEST_HEADER, "1"), ("sec-fetch-site", "same-origin")][..],
            &[
                (REQUEST_HEADER, "1"),
                ("origin", "http://127.0.0.1:8080"),
                ("host", "127.0.0.1:8080"),
            ],
        ];
        for pairs in own {
            assert!(from_own_page(&headers(pairs)), "{pairs:?}");
        }
        let other = [
            &[("sec-fetch-site", "same-origin")][..],
            &[(REQUEST_HEADER, "2"), ("sec-fetch-site", "same-origin")],
            &[(REQUEST_HEADER, "1"), ("sec-fetch-site", "cross-site")],
            &[(REQUEST_HEADER, "1"), ("sec-fetch-site", "same-site")],
            &[(REQUEST_HEADER, "1"), ("sec-fetch-site", "none")],
            &[(REQUEST_HEADER, "1")],
            &[
                (REQUEST_HEADER, "1"),
                ("origin", "http://evil.example"),
                ("host", "127.0.0.1:8080"),
            ],
            &[
                (REQUEST_HEADER, "1"),
                ("origin", "null"),
                ("host", "127.0.0.1:8080"),
            ],
            &[
                (REQUEST_HEADER, "1"),
                (REQUEST_HEADER, "1"),
                ("sec-fetch-site", "same-origin"),
            ],
        ];
        for pairs in other {
            assert!(!from_own_page(&headers(pairs)), "{pairs:?}");
        }
    }

    #[test]
    fn loopback_addresses_are_this_computer() {
        for address in ["127.0.0.1", "127.9.0.1", "::1", "::ffff:127.0.0.1"] {
            assert!(
                is_loopback(address.parse().unwrap_or(IpAddr::from([0, 0, 0, 0]))),
                "{address}"
            );
        }
        for address in ["10.0.0.1", "192.168.1.2", "::ffff:10.0.0.1", "fe80::1"] {
            assert!(
                !is_loopback(address.parse().unwrap_or(IpAddr::from([127, 0, 0, 1]))),
                "{address}"
            );
        }
    }
}
