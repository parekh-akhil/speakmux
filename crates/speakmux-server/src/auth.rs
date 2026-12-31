//! The gateway keys: what a request must carry to be served while
//! authentication is on (`[server.auth]`).
//!
//! A request carries its key as `Authorization: Bearer <key>`: one such
//! header, the scheme `Bearer` in any case, one space, then the key. Any
//! other form, no key and a key that is neither one of `[server.auth]` nor
//! an access key that is on ([`crate::access`]) get 401 with code
//! `invalid_api_key` and `WWW-Authenticate: Bearer`. `/health` needs no
//! key. A request for a provider's own API, under `/passthrough/`, may send
//! the gateway key where that provider's library puts a key: after `Token`,
//! or in `x-goog-api-key` or `X-API-Key-ID`. The app whose key let a request
//! through is kept for the usage log (`AppSlot`): the access key's number, or the name of the variable of
//! a key of `[server.auth]`.
//!
//! # Comparison in constant time
//!
//! The keys are read from their variables once, at start, and are held in
//! memory only; no message, log line or `Debug` output shows one. A key a
//! request sends is compared with every gateway key, each time all of
//! them, with no early return: the time an answer takes does not say which
//! key was close, nor how much of one was right. Each comparison is over
//! byte strings of the gateway key's length, with `subtle`'s constant-time
//! equality: the key sent is copied into a buffer of that length, and
//! whether the two lengths are equal is a constant-time comparison of its
//! own, combined with the other. What the time can tell is the length of
//! the key sent, which the sender knows.
//!
//! The time may also reveal the length of a gateway key, never its
//! content: the comparison runs over a buffer of the gateway key's length,
//! so a sender who measures answers closely enough could learn how long
//! each key is. That is accepted because a gateway key is meant to be long
//! and random: knowing its length leaves every one of its characters to be
//! guessed, and no answer says how many of them were right.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::header::{self, HeaderMap, HeaderName};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use speakmux_core::config::{ConfigError, SecretRef, SecretSource};
use speakmux_core::speech::Credential;
use speakmux_providers::pass_through::KEY_HEADERS;
use subtle::{Choice, ConditionallySelectable, ConstantTimeEq};

use crate::access::{AccessKeys, App};
use crate::admin::is_admin_path;
use crate::app::HEALTH;
use crate::body::unread;
use crate::error::{ApiError, Code};
use crate::pass_through::is_pass_through;
use crate::web::is_page;

/// The message of a request without a valid key.
const NO_VALID_KEY: &str =
    "the request has no valid gateway key: send it as `Authorization: Bearer <key>`";

/// The scheme of the `Authorization` header, compared in any case.
const SCHEME: &[u8] = b"Bearer";

/// The scheme that Deepgram's own library sends a key with.
const TOKEN: &[u8] = b"Token";

/// The gateway keys, read from their variables at start, each with the
/// name of its variable.
pub struct GatewayKeys {
    keys: Vec<(String, Credential)>,
}

impl GatewayKeys {
    /// Reads every key of `references` from `env`.
    ///
    /// # Errors
    ///
    /// Returns an error for each key whose variable is not set or holds
    /// only whitespace; its message names the variable, never a value.
    pub fn resolve(
        references: &[SecretRef],
        env: &dyn SecretSource,
    ) -> Result<Self, Vec<ConfigError>> {
        let (keys, errors): (Vec<_>, Vec<_>) = references
            .iter()
            .map(|reference| {
                let key = reference.resolve(env)?;
                Ok((reference.name().to_owned(), key))
            })
            .partition(Result::is_ok);
        if errors.is_empty() {
            Ok(Self {
                keys: keys.into_iter().filter_map(Result::ok).collect(),
            })
        } else {
            Err(errors.into_iter().filter_map(Result::err).collect())
        }
    }

    /// Whether `sent` is one of the keys, compared with each of them in
    /// constant time (see the module).
    #[must_use]
    pub fn admits(&self, sent: &[u8]) -> bool {
        self.admit(sent).is_some()
    }

    /// The name of the variable of the key `sent` is, compared with each of
    /// them in constant time (see the module).
    fn admit(&self, sent: &[u8]) -> Option<&str> {
        let keys: Vec<&[u8]> = self
            .keys
            .iter()
            .map(|(_, key)| key.expose().as_bytes())
            .collect();
        let (found, place) = matches_any(&keys, sent, equal);
        let place = usize::try_from(place).unwrap_or(usize::MAX);
        bool::from(found)
            .then(|| self.keys.get(place).map(|(name, _)| name.as_str()))
            .flatten()
    }
}

impl fmt::Debug for GatewayKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GatewayKeys({} keys)", self.keys.len())
    }
}

/// Whether `sent` equals one of `keys` by `equal`, which is asked of every
/// key whatever the earlier ones gave, and the place of the last one it
/// equals.
fn matches_any(
    keys: &[&[u8]],
    sent: &[u8],
    mut equal: impl FnMut(&[u8], &[u8]) -> Choice,
) -> (Choice, u64) {
    keys.iter()
        .zip(0_u64..)
        .fold((Choice::from(0), 0_u64), |(found, place), (key, at)| {
            let this = equal(key, sent);
            (found | this, u64::conditional_select(&place, &at, this))
        })
}

/// Whether `sent` equals `key`, in a time that depends on the two lengths
/// only: `sent` is compared over the length of `key`.
fn equal(key: &[u8], sent: &[u8]) -> Choice {
    let length = |bytes: &[u8]| u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let same_length = length(key).ct_eq(&length(sent));
    let mut fitted = vec![0_u8; key.len()];
    for (slot, byte) in fitted.iter_mut().zip(sent) {
        *slot = *byte;
    }
    same_length & fitted.as_slice().ct_eq(key)
}

/// The value of the header `name`, when the request has it once.
fn one<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a [u8]> {
    let mut values = headers.get_all(name).iter();
    match (values.next(), values.next()) {
        (Some(value), None) => Some(value.as_bytes()),
        _ => None,
    }
}

/// The key of `Authorization: Bearer <key>`, when `headers` have it once.
pub(crate) fn bearer(headers: &HeaderMap) -> Option<&[u8]> {
    one(headers, &header::AUTHORIZATION).and_then(|value| after(SCHEME, value))
}

/// The gateway key of a request for a provider's own API: where the
/// provider's own library puts a key, since the app gives it the gateway's.
/// `Authorization` decides when there is one.
fn own_header(headers: &HeaderMap) -> Option<&[u8]> {
    if headers.contains_key(header::AUTHORIZATION) {
        let value = one(headers, &header::AUTHORIZATION)?;
        return after(SCHEME, value).or_else(|| after(TOKEN, value));
    }
    let names = KEY_HEADERS;
    let mut named = names.iter().filter(|name| headers.contains_key(*name));
    match (named.next(), named.next()) {
        (Some(name), None) => one(headers, name).filter(|key| !key.is_empty()),
        _ => None,
    }
}

/// Whether `app` may call a provider's own API. A key of `[server.auth]` may,
/// since only the owner can write one, and an access key when it is let.
fn may_pass(door: &Door, app: &App) -> bool {
    match app {
        App::File(_) => true,
        App::Key(id) => door.access.as_ref().is_some_and(|keys| keys.passes(*id)),
    }
}

/// What [`require_key`] puts on a request for a provider's own API whose key
/// may make one.
#[derive(Clone, Copy)]
pub(crate) struct MayPass;

/// The key of an `Authorization` header value written `<scheme> <key>`: the
/// scheme in any case, one space, and a key that is not empty and does not
/// start with more whitespace.
fn after<'a>(wanted: &[u8], value: &'a [u8]) -> Option<&'a [u8]> {
    let (scheme, rest) = value.split_at_checked(wanted.len())?;
    let key = rest.strip_prefix(b" ")?;
    let starts_well = key
        .first()
        .is_some_and(|first| !first.is_ascii_whitespace());
    (scheme.eq_ignore_ascii_case(wanted) && starts_well).then_some(key)
}

/// What [`require_key`] needs: the keys of `[server.auth]`, the access
/// keys when the gateway has a store, and how long the body of a refused
/// request is read for before its connection is closed.
#[derive(Clone)]
pub(crate) struct Door {
    pub(crate) keys: Arc<GatewayKeys>,
    pub(crate) access: Option<AccessKeys>,
    pub(crate) drain_time: Duration,
}

/// Where [`require_key`] puts the app whose key let a request through, for
/// the log layer, which runs outside it and reads it once the answer is
/// ready.
#[derive(Clone, Default)]
pub(crate) struct AppSlot(Arc<Mutex<Option<App>>>);

impl AppSlot {
    fn set(&self, app: App) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(app);
    }

    /// Another place with the same app.
    pub(crate) fn copy(&self) -> Self {
        let app = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Self(Arc::new(Mutex::new(app.clone())))
    }

    /// The app, once [`require_key`] has put one.
    pub(crate) fn take(&self) -> Option<App> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// The middleware that lets a request through only with one of the keys, or
/// when it asks for `/health` or the web page ([`crate::web`]). With authentication off the application
/// does not have it. The body of a refused request is not read; what comes
/// of it is thrown away as [`unread`] says, so that a client that sends its
/// body first still sees the 401.
pub(crate) async fn require_key(
    State(door): State<Door>,
    request: Request,
    next: Next,
) -> Response {
    if request.uri().path() == HEALTH || is_page(&request) || is_admin_path(request.uri().path()) {
        return next.run(request).await;
    }
    let passing = is_pass_through(request.uri().path());
    let sent = if passing {
        own_header(request.headers())
    } else {
        bearer(request.headers())
    };
    let app = sent.and_then(|sent| {
        // Both are asked, so that the time does not say which kind of key
        // was sent.
        let file = door.keys.admit(sent).map(|name| App::File(name.to_owned()));
        let access = door.access.as_ref().and_then(|keys| keys.admit(sent));
        file.or(access.map(App::Key))
    });
    if let Some(app) = app {
        if let (App::Key(id), Some(keys)) = (&app, &door.access) {
            keys.used(*id, crate::models::unix_now());
        }
        let mut request = request;
        if passing && may_pass(&door, &app) {
            request.extensions_mut().insert(MayPass);
        }
        if let Some(slot) = request.extensions().get::<AppSlot>() {
            slot.set(app);
        }
        next.run(request).await
    } else {
        let answer = ApiError::new(Code::InvalidApiKey, NO_VALID_KEY).into_response();
        unread(answer, request.into_body(), door.drain_time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_compared_even_after_one_matched() {
        let keys: [&[u8]; 3] = [b"first", b"second", b"third"];
        let mut asked = Vec::new();

        let (found, place) = matches_any(&keys, b"second", |key, sent| {
            asked.push(key.to_vec());
            equal(key, sent)
        });

        assert!(bool::from(found));
        assert_eq!(place, 1);
        assert_eq!(
            asked,
            [b"first".to_vec(), b"second".to_vec(), b"third".to_vec()]
        );
    }

    #[test]
    fn a_key_equals_only_itself() {
        assert!(bool::from(equal(b"zq-key", b"zq-key")));
        for other in [&b"zq-kez"[..], b"zq-ke", b"zq-key0", b"", b"ZQ-KEY"] {
            assert!(!bool::from(equal(b"zq-key", other)), "{other:?}");
        }
        // A sent key that starts with the gateway key, padded with zeros,
        // is not taken for it.
        assert!(!bool::from(equal(b"zq-key", b"zq-key\0")));
    }

    #[test]
    fn the_bearer_scheme_is_read_in_any_case_with_one_space() {
        assert_eq!(after(SCHEME, b"Bearer zq-key"), Some(&b"zq-key"[..]));
        assert_eq!(after(SCHEME, b"bEARER zq-key"), Some(&b"zq-key"[..]));
        for refused in [
            &b"Bearer  zq-key"[..],
            b"Bearer",
            b"Bearer ",
            b"Bearerzq-key",
            b"Basic zq-key",
            b"Bearer \tzq-key",
            b"zq-key",
        ] {
            assert_eq!(after(SCHEME, refused), None, "{refused:?}");
        }
    }

    #[test]
    fn a_providers_library_may_send_the_key_in_its_own_header() {
        let key = |pairs: &[(&'static str, &'static str)]| {
            let mut headers = HeaderMap::new();
            for (name, value) in pairs {
                headers.append(*name, header::HeaderValue::from_static(value));
            }
            own_header(&headers).map(<[u8]>::to_vec)
        };
        let found = Some(b"zq-key".to_vec());
        assert_eq!(key(&[("authorization", "Bearer zq-key")]), found);
        assert_eq!(key(&[("authorization", "token zq-key")]), found);
        assert_eq!(key(&[("x-goog-api-key", "zq-key")]), found);
        assert_eq!(key(&[("x-api-key-id", "zq-key")]), found);
        let both = [("authorization", "Bearer zq-key"), ("x-goog-api-key", "x")];
        assert_eq!(key(&both), found, "`Authorization` decides");
        let refused: [&[(&'static str, &'static str)]; 6] = [
            &[],
            &[("x-goog-api-key", "")],
            &[("authorization", "Basic a"), ("x-goog-api-key", "zq-key")],
            &[("x-goog-api-key", "zq-key"), ("x-goog-api-key", "b")],
            &[("x-goog-api-key", "zq-key"), ("x-api-key-id", "zq-key")],
            &[("x-other", "zq-key")],
        ];
        for pairs in refused {
            assert_eq!(key(pairs), None, "{pairs:?}");
        }
    }

    #[test]
    fn keys_never_show_in_debug() {
        let keys = GatewayKeys {
            keys: vec![(
                "GATEWAY_KEY".to_owned(),
                Credential::new("zq-secret-key".to_owned()),
            )],
        };
        assert_eq!(format!("{keys:?}"), "GatewayKeys(1 keys)");
        assert_eq!(keys.admit(b"zq-secret-key"), Some("GATEWAY_KEY"));
        assert_eq!(keys.admit(b"zq-secret-kez"), None);
    }
}
