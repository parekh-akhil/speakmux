//! The web page: the playground and, in later stages, the dashboard, built
//! from `web/` into `web/dist` and embedded in the binary with the feature
//! `web-ui`.
//!
//! # Which requests are the page's
//!
//! A `GET` or `HEAD` request is the page's when its path is not `/health`
//! and not under `/v1` or `/passthrough`, and it names a file of the page, is
//! `/`, or comes from a browser that asks for HTML (`Accept: text/html`): a
//! browser that opens `/speak` gets `index.html`, and the page shows the right
//! screen.
//! Any other request goes on to the API as before, so an API client that
//! mistypes a path still gets 404 `not_found` in the OpenAI shape. The page
//! needs no gateway key: it holds no secret, and the API it calls asks for
//! one as for any client.
//!
//! # What an answer of the page carries
//!
//! - `Content-Security-Policy`, `X-Content-Type-Options`, `Referrer-Policy`,
//!   `Permissions-Policy`, `Cross-Origin-Opener-Policy` and
//!   `Cross-Origin-Resource-Policy` ([`SECURITY`]): the page runs only its
//!   own scripts and styles, talks only to its own origin, and may use the
//!   microphone only for itself.
//! - `Cache-Control`: a file under `/assets/` has a hash in its name and is
//!   cached for a year; every other file is checked again each time.
//! - `ETag`, from the file's SHA-256, and 304 for a matching
//!   `If-None-Match`.
//! - `Content-Encoding: br` and `Vary: Accept-Encoding` when the build wrote
//!   a Brotli copy of the file and the browser accepts Brotli.

mod files;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{self, HeaderMap, HeaderName, HeaderValue};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::app::HEALTH;

pub use files::built;

/// The security headers of every answer of the page, by name and value.
///
/// The policy allows `blob:` media for the speech and recordings the page
/// plays, and `data:` images for small icons; nothing else comes from
/// anywhere but the page's own origin. The one inline style it allows, by
/// its hash, is the rule React Aria adds to the page for touch screens
/// (`touch-action` on pressable elements); the page's own CSS holds the same
/// rule, so the page works the same if a new React Aria writes it otherwise.
pub const SECURITY: [(HeaderName, &str); 6] = [
    (
        header::CONTENT_SECURITY_POLICY,
        "default-src 'none'; script-src 'self'; style-src 'self' 'sha256-38RhXrc7EdReTKsOm23ZPOCUgniTUUcjky8QOOrQx6o='; img-src 'self' data:; \
         font-src 'self'; connect-src 'self'; media-src 'self' blob:; worker-src 'self'; \
         manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
    ),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::REFERRER_POLICY, "no-referrer"),
    (
        HeaderName::from_static("permissions-policy"),
        "microphone=(self), camera=(), geolocation=(), payment=(), usb=()",
    ),
    (
        HeaderName::from_static("cross-origin-opener-policy"),
        "same-origin",
    ),
    (
        HeaderName::from_static("cross-origin-resource-policy"),
        "same-origin",
    ),
];

/// How long a file whose name holds its hash may be kept.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// The cache rule of every other file: kept, but checked again each time.
const CHECK_AGAIN: &str = "no-cache";

/// Whether `request` is a request for the page (see the module).
pub fn is_page(request: &Request) -> bool {
    let path = request.uri().path();
    let readable = matches!(*request.method(), Method::GET | Method::HEAD);
    let api = path == HEALTH
        || path == "/v1"
        || path.starts_with("/v1/")
        || crate::pass_through::is_pass_through(path)
        || crate::admin::is_admin_path(path);
    readable
        && !api
        && (path == "/" || files::find(path).is_some() || wants_html(request.headers()))
}

/// Whether the client asks for HTML, as a browser does when it opens a page.
fn wants_html(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| value.contains("text/html"))
}

/// Whether the client accepts Brotli.
fn accepts_brotli(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|coding| {
            let mut parts = coding.split(';');
            let name = parts.next().unwrap_or("").trim();
            let refused =
                parts.any(|part| matches!(part.trim(), "q=0" | "q=0.0" | "q=0.00" | "q=0.000"));
            name.eq_ignore_ascii_case("br") && !refused
        })
}

/// The answer of the page to `request`, which [`is_page`] took: the file it
/// names, or `index.html` for any other path, or a page that says how to
/// build the web app when it was not built into this binary.
pub fn answer(request: &Request) -> Response {
    let path = request.uri().path();
    let Some(file) = files::find(path).or_else(|| files::find("/index.html")) else {
        return secured(not_built());
    };
    let brotli = file.brotli.filter(|_| accepts_brotli(request.headers()));
    let etag = format!(
        "\"{}{}\"",
        file.hash,
        if brotli.is_some() { "-br" } else { "" }
    );
    let fresh = request
        .headers()
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|tag| tag.trim() == etag || tag.trim() == "*");
    let cache = if file.name.starts_with("assets/") {
        IMMUTABLE
    } else {
        CHECK_AGAIN
    };
    let mut response = if fresh {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let bytes = brotli.unwrap_or(file.bytes);
        let mut response = Response::new(Body::from(bytes));
        insert(&mut response, header::CONTENT_TYPE, file.media_type);
        if brotli.is_some() {
            insert(&mut response, header::CONTENT_ENCODING, "br");
        }
        response
    };
    insert(&mut response, header::CACHE_CONTROL, cache);
    if file.brotli.is_some() {
        insert(&mut response, header::VARY, "Accept-Encoding");
    }
    if let Ok(value) = HeaderValue::from_str(&etag) {
        response.headers_mut().insert(header::ETAG, value);
    }
    secured(response)
}

fn insert(response: &mut Response, name: HeaderName, value: &'static str) {
    response
        .headers_mut()
        .insert(name, HeaderValue::from_static(value));
}

/// `response` with the security headers of the page.
fn secured(mut response: Response) -> Response {
    for (name, value) in SECURITY {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    response
}

/// The page served when the web app is not in this binary.
fn not_built() -> Response {
    let mut response = Response::new(Body::from(files::NOT_BUILT));
    insert(
        &mut response,
        header::CONTENT_TYPE,
        "text/html; charset=utf-8",
    );
    insert(&mut response, header::CACHE_CONTROL, CHECK_AGAIN);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_static(value));
        }
        map
    }

    #[test]
    fn brotli_is_taken_only_when_accepted() {
        assert!(accepts_brotli(&headers(&[(
            "accept-encoding",
            "gzip, deflate, br, zstd"
        )])));
        assert!(accepts_brotli(&headers(&[("accept-encoding", "BR;q=0.5")])));
        assert!(!accepts_brotli(&headers(&[("accept-encoding", "br;q=0")])));
        assert!(!accepts_brotli(&headers(&[("accept-encoding", "gzip")])));
        assert!(!accepts_brotli(&headers(&[])));
    }

    #[test]
    fn a_browser_asks_for_html() {
        assert!(wants_html(&headers(&[(
            "accept",
            "text/html,application/xhtml+xml;q=0.9,*/*;q=0.8"
        )])));
        assert!(!wants_html(&headers(&[("accept", "application/json")])));
        assert!(!wants_html(&headers(&[])));
    }
}
