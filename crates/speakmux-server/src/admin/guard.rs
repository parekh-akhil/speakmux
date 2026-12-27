//! The checks every request to the admin API passes before its endpoint:
//! where it comes from, whether a change comes from the gateway's own page,
//! and, for most endpoints, a running session.
//!
//! # Where a request comes from
//!
//! While `allow_remote` is off, only this computer is answered. The address
//! of the connection does not settle that: a reverse proxy on this computer
//! connects from a loopback address too, for whoever it serves. So a request
//! must also carry no header that a proxy adds ([`FORWARDED`]), name this
//! computer in `Host`, and, when it has an `Origin`, come from a page of this
//! computer. The check of `Host` also refuses a site whose name was pointed
//! at this computer (DNS rebinding).
//!
//! A proxy that rewrites `Host` to the gateway's address and adds no header,
//! as nginx does with a bare `proxy_pass`, leaves nothing to tell its requests
//! from local ones, except the `Origin` of a browser. That is why
//! `docs/configuration.md` says to keep `/admin/api` out of such a proxy.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::command::{self, FromCommand};
use super::session::current;
use super::{Admin, AdminError};
use crate::app::AppState;
use crate::host::is_local;

/// The header every change must carry with the value `1`. A page of another
/// site cannot add it without the gateway's permission, which it never
/// gives.
pub const REQUEST_HEADER: &str = "x-speakmux-request";

/// The headers that proxies add to a request they pass on. Every name that
/// starts with [`FORWARDED_PREFIX`] counts too.
const FORWARDED: &[&str] = &[
    "forwarded",
    "via",
    "x-real-ip",
    "x-client-ip",
    "x-cluster-client-ip",
    "x-envoy-external-address",
    "x-original-forwarded-for",
    "x-original-host",
    "cf-connecting-ip",
    "true-client-ip",
    "fastly-client-ip",
];

/// The start of `X-Forwarded-For`, `X-Forwarded-Host`, `X-Forwarded-Proto`
/// and their kin.
const FORWARDED_PREFIX: &str = "x-forwarded";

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
    let local_only = !admin.allow_remote();
    let headers = request.headers();
    if local_only && !(peer(request).is_some_and(is_loopback) && sent_directly(headers)) {
        return Err(AdminError::NotLocal);
    }
    let changes = !matches!(*request.method(), Method::GET | Method::HEAD);
    if changes && !from_own_page(headers) {
        return Err(AdminError::ForbiddenOrigin);
    }
    // After the check above, which says more of a change from another site.
    if local_only && !from_local_page(headers) {
        return Err(AdminError::NotLocal);
    }
    Ok(())
}

/// Whether a request comes from a program on this computer, by the rules of
/// the admin API without `allow_remote`.
pub(crate) fn from_this_computer(request: &Request) -> bool {
    let headers = request.headers();
    peer(request).is_some_and(is_loopback) && sent_directly(headers) && from_local_page(headers)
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

/// Whether the headers name this computer as the one `Host` and none of them
/// says that a proxy passed the request on.
fn sent_directly(headers: &HeaderMap) -> bool {
    let passed_on = headers.keys().any(|name| {
        let name = name.as_str();
        name.starts_with(FORWARDED_PREFIX) || FORWARDED.contains(&name)
    });
    !passed_on && one(headers, header::HOST.as_str()).is_some_and(is_local)
}

/// Whether the request has no `Origin`, or one that names a page of this
/// computer, on any port.
fn from_local_page(headers: &HeaderMap) -> bool {
    !headers.contains_key(header::ORIGIN)
        || one(headers, header::ORIGIN.as_str())
            .and_then(authority)
            .is_some_and(is_local)
}

/// The value of the header `name`, when there is exactly one and it is text.
fn one<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    match (values.next(), values.next()) {
        (Some(value), None) => value.to_str().ok(),
        _ => None,
    }
}

/// The host and port of `origin`, when it is one of HTTP or HTTPS.
fn authority(origin: &str) -> Option<&str> {
    origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
}

/// Whether a change comes from the gateway's own page: it carries
/// [`REQUEST_HEADER`] with the value `1`, and the browser says it is from
/// the same origin (`Sec-Fetch-Site: same-origin`), or, from a browser that
/// does not send that header, its `Origin` names the host it was sent to.
fn from_own_page(headers: &HeaderMap) -> bool {
    if one(headers, REQUEST_HEADER) != Some("1") {
        return false;
    }
    if let Some(site) = one(headers, "sec-fetch-site") {
        return site.eq_ignore_ascii_case("same-origin");
    }
    let origin = one(headers, header::ORIGIN.as_str()).and_then(authority);
    let host = one(headers, header::HOST.as_str());
    origin
        .zip(host)
        .is_some_and(|(origin, host)| origin.eq_ignore_ascii_case(host))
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
    fn a_request_sent_directly_names_this_computer_and_no_proxy() {
        for host in ["127.0.0.1:8080", "localhost:8080", "[::1]:8080"] {
            assert!(sent_directly(&headers(&[("host", host)])), "{host}");
        }
        for host in ["voice.example.com", "192.168.1.2:8080", ""] {
            assert!(!sent_directly(&headers(&[("host", host)])), "{host}");
        }
        assert!(!sent_directly(&headers(&[])), "no host");
        assert!(
            !sent_directly(&headers(&[("host", "localhost"), ("host", "localhost")])),
            "two hosts"
        );
        let more = [
            "x-forwarded",
            "x-forwarded-for",
            "x-forwarded-host",
            "x-forwarded-proto",
            "x-forwarded-port",
        ];
        for name in FORWARDED.iter().copied().chain(more) {
            let passed_on = headers(&[("host", "127.0.0.1:8080"), (name, "")]);
            assert!(!sent_directly(&passed_on), "{name}");
        }
    }

    #[test]
    fn an_origin_must_name_this_computer() {
        assert!(from_local_page(&headers(&[])), "no origin");
        for origin in [
            "http://127.0.0.1:8080",
            "http://localhost:5173",
            "https://localhost",
        ] {
            assert!(from_local_page(&headers(&[("origin", origin)])), "{origin}");
        }
        for origin in [
            "https://voice.example.com",
            "http://localhost.example.com",
            "null",
            "localhost",
            "",
        ] {
            assert!(
                !from_local_page(&headers(&[("origin", origin)])),
                "{origin}"
            );
        }
        let two = headers(&[
            ("origin", "http://localhost"),
            ("origin", "http://localhost"),
        ]);
        assert!(!from_local_page(&two));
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
