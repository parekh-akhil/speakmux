//! The check of where a request comes from while authentication is off.
//!
//! With `[server.auth] enabled = false` the gateway listens on a loopback
//! address and asks no key, so anything on this computer may use it. A web
//! page in a browser on this computer could too, by two tricks, and this
//! check refuses both:
//!
//! - DNS rebinding: a site whose name first points to its own server, then
//!   to `127.0.0.1`, so that its page talks to the gateway as if it were its
//!   own origin. Such a request carries the site's name in `Host`. Only
//!   `localhost`, a name under `.localhost` and a loopback address, with any
//!   port, are taken.
//! - A request a page of another site sends without reading the answer,
//!   such as a form that posts a recording. Browsers mark it
//!   `Sec-Fetch-Site: cross-site`, and it is refused.
//!
//! `/health` is not checked. The answer of a refused request is 403
//! `forbidden_host`, and its body is not read.

use std::net::IpAddr;
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::app::HEALTH;
use crate::body::unread;
use crate::error::{ApiError, Code};

/// What the check needs: how long the body of a refused request is read for.
#[derive(Clone, Copy)]
pub(crate) struct Gate {
    pub(crate) drain_time: Duration,
}

/// The middleware of the check (see the module).
pub(crate) async fn same_machine(
    State(gate): State<Gate>,
    request: Request,
    next: Next,
) -> Response {
    if request.uri().path() == HEALTH || allowed(request.headers()) {
        return next.run(request).await;
    }
    let answer = ApiError::of(Code::ForbiddenHost).into_response();
    unread(answer, request.into_body(), gate.drain_time)
}

/// Whether the headers name a host of this computer and the request is not
/// a browser's request from another site.
pub(crate) fn allowed(headers: &HeaderMap) -> bool {
    let cross_site = headers
        .get_all("sec-fetch-site")
        .iter()
        .any(|value| value.as_bytes().eq_ignore_ascii_case(b"cross-site"));
    let mut hosts = headers.get_all(header::HOST).iter();
    let local = match (hosts.next(), hosts.next()) {
        (Some(value), None) => value.to_str().is_ok_and(is_local),
        // HTTP/1.1 requires a Host; a request without one did not come from
        // a browser, which always sends it.
        (None, None) => true,
        _ => false,
    };
    local && !cross_site
}

/// Whether a request that opens a WebSocket may come from where it says. Any
/// page can open one, and the browser lets it read what comes back, so an
/// `Origin` must be that of the gateway itself: the host the request was
/// sent to. A program that is no browser sends none.
pub(crate) fn own_origin(headers: &HeaderMap) -> bool {
    let mut origins = headers.get_all(header::ORIGIN).iter();
    let (origin, more) = (origins.next(), origins.next());
    let Some(origin) = origin else {
        return true;
    };
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let authority = origin.to_str().ok().and_then(|origin| {
        origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"))
    });
    match (authority, host, more) {
        (Some(authority), Some(host), None) => authority.eq_ignore_ascii_case(host),
        _ => false,
    }
}

/// Whether `host`, a `Host` header value, names this computer.
pub(crate) fn is_local(host: &str) -> bool {
    let name = without_port(host.trim());
    if name.is_empty() {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    let lower = lower.strip_suffix('.').unwrap_or(&lower);
    if lower == "localhost" || lower.ends_with(".localhost") {
        return true;
    }
    let address = lower
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(lower);
    address.parse::<IpAddr>().is_ok_and(|ip| match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => {
            v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
    })
}

/// `host` without its port, keeping the brackets of an IPv6 address.
fn without_port(host: &str) -> &str {
    if host.starts_with('[') {
        return host.find(']').map_or(host, |end| &host[..=end]);
    }
    match host.rsplit_once(':') {
        Some((name, port))
            if !name.contains(':') && port.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            name
        }
        _ => host,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn names_of_this_computer_are_local() {
        for host in [
            "localhost",
            "localhost:8080",
            "LOCALHOST.",
            "app.localhost:3000",
            "127.0.0.1",
            "127.0.0.1:8080",
            "127.8.9.10:1",
            "[::1]",
            "[::1]:8080",
            "[::ffff:127.0.0.1]:8080",
        ] {
            assert!(is_local(host), "{host}");
        }
    }

    #[test]
    fn other_names_are_not() {
        for host in [
            "",
            "example.com",
            "attacker.example:8080",
            "localhost.example.com",
            "127.0.0.1.nip.io",
            "10.0.0.5:8080",
            "[::2]:8080",
            "0.0.0.0:8080",
            "evil-localhost",
        ] {
            assert!(!is_local(host), "{host}");
        }
    }

    #[test]
    fn a_cross_site_request_is_refused() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8080"));
        assert!(allowed(&headers));
        headers.insert("sec-fetch-site", HeaderValue::from_static("same-origin"));
        assert!(allowed(&headers));
        headers.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
        assert!(!allowed(&headers));
    }

    #[test]
    fn only_the_gateways_own_pages_may_open_a_socket() {
        let from = |origins: &[&'static str]| {
            let mut headers = HeaderMap::new();
            headers.insert(header::HOST, HeaderValue::from_static("gw.example:8080"));
            for origin in origins {
                headers.append(header::ORIGIN, HeaderValue::from_static(origin));
            }
            own_origin(&headers)
        };
        assert!(from(&[]), "a program that is no browser");
        assert!(from(&["http://gw.example:8080"]));
        assert!(from(&["https://GW.example:8080"]));
        for other in [
            "http://gw.example",
            "https://attacker.example",
            "http://gw.example:8080.attacker.example",
            "null",
            "",
        ] {
            assert!(!from(&[other]), "{other}");
        }
        assert!(!from(&["http://gw.example:8080", "http://gw.example:8080"]));
    }

    #[test]
    fn two_hosts_are_refused() {
        let mut headers = HeaderMap::new();
        headers.append(header::HOST, HeaderValue::from_static("127.0.0.1"));
        headers.append(header::HOST, HeaderValue::from_static("example.com"));
        assert!(!allowed(&headers));
    }
}
