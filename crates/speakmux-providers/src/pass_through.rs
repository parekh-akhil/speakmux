//! Calls to a provider's own API that an app makes through the gateway with
//! its gateway key (decision record 0017).
//!
//! A [`PassThrough`] belongs to one provider entry. It says which paths of
//! the provider an app may call ([`PassThrough::find`]) and makes the call
//! ([`PassThrough::send`]). It is the one place that decides what leaves:
//!
//! - **Only the provider's server.** The address is the fixed root of the
//!   kind, or the `base_url` of an entry that has one, and the path the app
//!   wrote. The two are put together as text, and an address that does not
//!   read back as exactly that is refused. So is a path that climbs, in any
//!   spelling.
//! - **No key of the app's, and no other provider's.** Every header that some
//!   kind of provider reads a key from is taken off, then the entry's own key
//!   is set. So is any other header that repeats the app's key. A query that
//!   carries a key is refused, because it would be sent on.
//! - **Nothing about the app's network or browser**: no cookie, origin or
//!   forwarding header.
//!
//! What comes back is cleaned in the same way by [`answer_headers`].

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};

use bytes::Bytes;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderName, HeaderValue};
use reqwest::{Method, StatusCode};
use speakmux_core::config::{Passthrough, Strategy};
use speakmux_core::speech::{Credential, ErrorKind, ProviderError};
use url::Url;

use crate::upstream;

/// What a provider answers a call with.
pub use reqwest::Response as Answer;

/// What the log says of an endpoint that is not one of the kind's own list:
/// one of the provider's that only `passthrough = "all"` reaches.
pub const OTHER_ENDPOINT: &str = "(other)";

/// The headers, besides `Authorization`, that some kind of provider reads its
/// key from. An app may send its gateway key in them, as a provider's own
/// library does.
pub const KEY_HEADERS: [HeaderName; 3] = [GOOGLE_KEY, GNANI_KEY, SARVAM_KEY];

const REDIRECTED: &str = "the provider redirected the call to another address";

const GOOGLE_KEY: HeaderName = HeaderName::from_static("x-goog-api-key");
const GNANI_KEY: HeaderName = HeaderName::from_static("x-api-key-id");
const SARVAM_KEY: HeaderName = HeaderName::from_static("api-subscription-key");

/// The names a query may give a key.
const KEY_PARAMETERS: [&str; 6] = [
    "key",
    "api_key",
    "apikey",
    "api-key",
    "access_token",
    "token",
];

/// Headers of the app's that are not sent on, besides those whose name starts
/// with one of [`NOT_SENT_PREFIXES`]: what belongs to its connection to the
/// gateway, what says where it runs, and what could make the provider read the
/// request as another one.
const NOT_SENT: [&str; 22] = [
    "authorization",
    "api-key",
    "connection",
    "content-length",
    "cookie",
    "expect",
    "forwarded",
    "host",
    "keep-alive",
    "origin",
    "referer",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "via",
    "x-api-key",
    "x-http-method",
    "x-http-method-override",
    "x-method-override",
    "x-real-ip",
    "x-should-retry",
];

const NOT_SENT_PREFIXES: [&str; 5] = ["proxy-", "sec-", "x-forwarded-", "x-speakmux-", "cf-"];

/// Headers of the provider's that are not passed back, besides those whose
/// name starts with one of [`NOT_GIVEN_PREFIXES`]: what belongs to its
/// connection to the gateway, and what would speak for the gateway's own
/// address, where the admin page lives.
const NOT_GIVEN: [&str; 17] = [
    "alt-svc",
    "clear-site-data",
    "connection",
    "content-security-policy",
    "content-security-policy-report-only",
    "keep-alive",
    "link",
    "refresh",
    "service-worker-allowed",
    "set-cookie",
    "set-cookie2",
    "strict-transport-security",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "x-content-type-options",
];

const NOT_GIVEN_PREFIXES: [&str; 3] = ["access-control-", "proxy-", "x-speakmux-"];

/// How a kind of provider reads its key.
#[derive(Debug, Clone, Copy)]
pub(crate) enum KeyHeader {
    /// `Authorization: Bearer <key>`.
    Bearer,
    /// `Authorization: Token <key>`.
    Token,
    /// `x-goog-api-key: <key>`.
    Google,
    /// `X-API-Key-ID: <key>`.
    Gnani,
    /// `api-subscription-key: <key>`.
    Sarvam,
}

impl KeyHeader {
    /// The header that carries `key`.
    fn with(self, key: &Credential) -> Result<(HeaderName, HeaderValue), ProviderError> {
        let (name, prefix) = match self {
            Self::Bearer => (AUTHORIZATION, "Bearer "),
            Self::Token => (AUTHORIZATION, "Token "),
            Self::Google => (GOOGLE_KEY, ""),
            Self::Gnani => (GNANI_KEY, ""),
            Self::Sarvam => (SARVAM_KEY, ""),
        };
        Ok((name, upstream::header_value(prefix, key.expose())?))
    }
}

/// One endpoint of a provider: a method and a path. In the path, `{id}` is a
/// part the app chooses. As the last part of a path it may hold more than one
/// segment, because the names of some models have a `/`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Endpoint {
    post: bool,
    path: &'static str,
}

impl Endpoint {
    pub(crate) const fn get(path: &'static str) -> Self {
        Self { post: false, path }
    }

    pub(crate) const fn post(path: &'static str) -> Self {
        Self { post: true, path }
    }

    fn method(&self) -> Method {
        if self.post { Method::POST } else { Method::GET }
    }

    #[cfg(test)]
    pub(crate) fn parts(&self) -> (Method, &'static str) {
        (self.method(), self.path)
    }

    fn is(&self, method: &Method, path: &str) -> bool {
        *method == self.method() && matches(self.path, path)
    }
}

/// Whether `path` is one that `pattern` describes.
fn matches(pattern: &str, path: &str) -> bool {
    let Some((before, after)) = pattern.split_once("{id}") else {
        return pattern == path;
    };
    let id = path
        .strip_prefix(before)
        .and_then(|rest| rest.strip_suffix(after));
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.@".contains(&byte);
    id.is_some_and(|id| {
        let segment = |segment: &str| !segment.is_empty() && segment.bytes().all(plain);
        if after.is_empty() {
            id.split('/').all(segment)
        } else {
            segment(id)
        }
    })
}

/// The API of a kind of provider, as an app reaches it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Native {
    /// The address of the kind; `None` for a kind that is told its address.
    pub base_url: Option<&'static str>,
    /// The end of that address that the paths of the provider's own library
    /// start with, and that an app therefore writes: `/v1` for one that calls
    /// `/v1/listen`.
    pub below: &'static str,
    pub key: KeyHeader,
    /// What `passthrough = "speech"` reaches.
    pub endpoints: &'static [Endpoint],
}

/// Why a call is refused before anything is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The path could mean another one than it says.
    Path,
    /// The entry does not reach this method and path.
    Endpoint,
    /// The query carries a key, or changes what the request is.
    Query,
}

/// A call that may be made.
#[derive(Debug)]
pub struct Found {
    url: Url,
    method: Method,
    /// The endpoint as the log names it, with its `{id}` unfilled, or
    /// [`OTHER_ENDPOINT`].
    pub endpoint: &'static str,
}

/// A key of an entry and the client its calls leave through.
struct Way {
    client: reqwest::Client,
    name: HeaderName,
    value: HeaderValue,
    key: Credential,
}

/// The provider's own API, for the apps that may call it through one provider
/// entry. Its `Debug` output shows no key.
pub struct PassThrough {
    native: Native,
    root: Url,
    reach: Passthrough,
    ways: Vec<Way>,
    /// Where the next call starts among the keys, when they take turns.
    turn: Option<AtomicUsize>,
}

impl fmt::Debug for PassThrough {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PassThrough")
            .field("reach", &self.reach)
            .field("keys", &self.ways.len())
            .finish_non_exhaustive()
    }
}

impl PassThrough {
    /// That of an entry of the kind `native`, at `base_url` when the entry
    /// sets one, with its keys in order, each with the client its calls leave
    /// through. `None` when `reach` is [`Passthrough::Off`], or for an entry
    /// with no address or no key.
    ///
    /// # Errors
    ///
    /// An error of the adapter when a key cannot go in a header.
    pub(crate) fn new(
        native: Native,
        base_url: Option<&Url>,
        reach: Passthrough,
        strategy: Strategy,
        keys: Vec<(reqwest::Client, Credential)>,
    ) -> Result<Option<Self>, ProviderError> {
        let fixed = || native.base_url.and_then(|fixed| Url::parse(fixed).ok());
        let Some(base_url) = base_url.cloned().or_else(fixed) else {
            return Ok(None);
        };
        if reach == Passthrough::Off || keys.is_empty() {
            return Ok(None);
        }
        let ways = keys
            .into_iter()
            .map(|(client, key)| {
                let (name, value) = native.key.with(&key)?;
                Ok(Way {
                    client,
                    name,
                    value,
                    key,
                })
            })
            .collect::<Result<Vec<_>, ProviderError>>()?;
        Ok(Some(Self {
            native,
            root: root(&base_url, native.below),
            reach,
            ways,
            turn: (strategy == Strategy::RoundRobin).then(AtomicUsize::default),
        }))
    }

    /// The call of `method` to `path`, which is the part of the app's address
    /// after the entry's name, as it was written, with `query`.
    ///
    /// # Errors
    ///
    /// Why it is refused. Nothing was sent.
    pub fn find(&self, method: &Method, path: &str, query: Option<&str>) -> Result<Found, Refusal> {
        if !is_plain(path) {
            return Err(Refusal::Path);
        }
        let listed = self
            .native
            .endpoints
            .iter()
            .find(|endpoint| endpoint.is(method, path));
        let endpoint = match (listed, self.reach) {
            (Some(endpoint), Passthrough::Speech | Passthrough::All) => endpoint.path,
            (None, Passthrough::All) => OTHER_ENDPOINT,
            _ => return Err(Refusal::Endpoint),
        };
        if query.is_some_and(carries_a_key) {
            return Err(Refusal::Query);
        }
        let url = self.address(path, query).ok_or(Refusal::Path)?;
        Ok(Found {
            url,
            method: method.clone(),
            endpoint,
        })
    }

    /// The address of `path` under the root. `None` when it does not read
    /// back as exactly the root, then the path, then the query.
    fn address(&self, path: &str, query: Option<&str>) -> Option<Url> {
        let before = self.root.path().trim_end_matches('/');
        let whole = format!("{before}{path}");
        let mut text = format!("{}{whole}", self.root.origin().ascii_serialization());
        if let Some(query) = query {
            text.push('?');
            text.push_str(query);
        }
        let url = Url::parse(&text).ok()?;
        let same = url.origin() == self.root.origin()
            && url.path() == whole
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none();
        same.then_some(url)
    }

    /// Makes the call `found` with the headers of the app's request that may
    /// be sent on, `body`, and the next key of the entry. There is no second
    /// try. The answer is the provider's, whatever its status is, but for a
    /// redirect.
    ///
    /// # Errors
    ///
    /// A `Transport` or `Timeout` error when there is no answer, or when a
    /// proxy refuses its user name or password, and an `InvalidResponse` error
    /// for a redirect, which is not followed or passed on: it would take the
    /// app, with its gateway key, to another address.
    pub async fn send(
        &self,
        found: Found,
        headers: &HeaderMap,
        body: Bytes,
    ) -> Result<(Answer, Used<'_>), ProviderError> {
        let place = match &self.turn {
            Some(turn) => turn.fetch_add(1, Ordering::Relaxed) % self.ways.len().max(1),
            None => 0,
        };
        let Some(way) = self.ways.get(place) else {
            // An entry has a key, or it has no pass-through.
            return Err(ProviderError::new(
                ErrorKind::Auth,
                "the provider has no key",
            ));
        };
        let mut request = way
            .client
            .request(found.method, found.url)
            .headers(request_headers(headers))
            .header(way.name.clone(), way.value.clone());
        if !body.is_empty() {
            request = request.body(body);
        }
        let answer = request
            .send()
            .await
            .map_err(|error| upstream::from_send(&error))?;
        let status = answer.status();
        if status == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
            return Err(ProviderError::new(
                ErrorKind::Transport,
                upstream::PROXY_REFUSED_USER,
            ));
        }
        if status.is_redirection() && status != StatusCode::NOT_MODIFIED {
            return Err(ProviderError::new(ErrorKind::InvalidResponse, REDIRECTED));
        }
        Ok((answer, Used(&way.key)))
    }
}

/// The key a call was made with, for [`answer_headers`].
#[derive(Debug, Clone, Copy)]
pub struct Used<'a>(&'a Credential);

/// `base_url` without `below`, its end.
fn root(base_url: &Url, below: &str) -> Url {
    let mut root = base_url.clone();
    let path = base_url.path().trim_end_matches('/');
    let path = path.strip_suffix(below).unwrap_or(path).to_owned();
    root.set_path(&path);
    root
}

/// Whether `path` means only what it says: it starts with `/`, no segment is
/// empty but the last, none is `.` or `..`, and none hides one of these, a
/// slash or another percent sign behind an encoding.
fn is_plain(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    if rest.contains('\\') {
        return false;
    }
    let mut segments = rest.split('/').peekable();
    while let Some(segment) = segments.next() {
        if segment.is_empty() {
            // `/v1/` is a path of its own; `//` could be read as a host.
            return segments.peek().is_none() && rest.len() > 1;
        }
        let Some(plain) = decoded(segment) else {
            return false;
        };
        let hidden = |byte: &u8| matches!(byte, b'/' | b'\\' | b'%' | 0..=0x1f | 0x7f);
        if plain.iter().any(hidden) {
            return false;
        }
        // Some servers cut a segment at `;`.
        let name = plain.split(|byte| *byte == b';').next().unwrap_or_default();
        if name == b"." || name == b".." || name.is_empty() {
            return false;
        }
    }
    true
}

/// `text` with its percent encoding taken off once; `None` when a percent
/// sign is not followed by two hexadecimal digits.
fn decoded(text: &str) -> Option<Vec<u8>> {
    let mut bytes = text.bytes();
    let mut plain = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        plain.push(if byte == b'%' {
            let digit = |byte: Option<u8>| char::from(byte?).to_digit(16);
            let (high, low) = (digit(bytes.next())?, digit(bytes.next())?);
            u8::try_from(high * 16 + low).ok()?
        } else {
            byte
        });
    }
    Some(plain)
}

/// Whether `query` names a parameter that carries a key, or one of Google's
/// that sets headers or the method of the request (`$httpHeaders`).
fn carries_a_key(query: &str) -> bool {
    query.split(['&', ';']).any(|pair| {
        let name = pair.split('=').next().unwrap_or_default().replace('+', " ");
        let Some(name) = decoded(&name) else {
            return true;
        };
        let name = String::from_utf8_lossy(&name).trim().to_ascii_lowercase();
        KEY_PARAMETERS.contains(&name.as_str())
            || name.trim_start_matches('$').starts_with("http")
            || name.contains('%')
    })
}

/// The headers of the app's request that are sent on.
fn request_headers(headers: &HeaderMap) -> HeaderMap {
    let keys = sent_keys(headers);
    let named = named_by_connection(headers);
    let mut sent = HeaderMap::new();
    for (name, value) in headers {
        let kept = !KEY_HEADERS.contains(name)
            && !NOT_SENT.contains(&name.as_str())
            && !starts_with_any(name, &NOT_SENT_PREFIXES)
            && !named.iter().any(|named| named == name.as_str())
            && !keys.iter().any(|key| holds(value.as_bytes(), key));
        if kept {
            sent.append(name.clone(), value.clone());
        }
    }
    sent
}

/// The keys an app may have sent: the values of the headers a key travels in,
/// without their scheme.
fn sent_keys(headers: &HeaderMap) -> Vec<Vec<u8>> {
    let mut keys: Vec<Vec<u8>> = Vec::new();
    for value in headers.get_all(AUTHORIZATION) {
        let bytes = value.as_bytes();
        let key = bytes.splitn(2, |byte| *byte == b' ').last();
        keys.extend(key.map(<[u8]>::to_vec));
    }
    for name in &KEY_HEADERS {
        let values = headers.get_all(name).iter();
        keys.extend(values.map(|value| value.as_bytes().to_vec()));
    }
    keys.retain(|key| !key.is_empty());
    keys
}

/// The headers that `Connection` says belong to this connection only.
fn named_by_connection(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all(reqwest::header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(|name| name.trim().to_ascii_lowercase())
        .collect()
}

fn starts_with_any(name: &HeaderName, prefixes: &[&str]) -> bool {
    prefixes
        .iter()
        .any(|prefix| name.as_str().starts_with(prefix))
}

/// Whether `value` holds `key`.
fn holds(value: &[u8], key: &[u8]) -> bool {
    !key.is_empty() && value.windows(key.len()).any(|part| part == key)
}

/// The headers of the provider's answer that the app gets: none that belongs
/// to the connection, sets a cookie, speaks for the gateway's address or
/// repeats the key the call was made with.
#[must_use]
pub fn answer_headers(headers: &HeaderMap, used: Used<'_>) -> HeaderMap {
    let named = named_by_connection(headers);
    let mut given = HeaderMap::new();
    for (name, value) in headers {
        let kept = !NOT_GIVEN.contains(&name.as_str())
            && !starts_with_any(name, &NOT_GIVEN_PREFIXES)
            && !named.iter().any(|named| named == name.as_str())
            && !holds(value.as_bytes(), used.0.expose().as_bytes());
        if kept {
            given.append(name.clone(), value.clone());
        }
    }
    given
}

#[cfg(test)]
#[path = "pass_through_tests.rs"]
mod tests;
