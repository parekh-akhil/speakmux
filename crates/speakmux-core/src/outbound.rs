//! How calls leave the gateway: one HTTP client for each way out a
//! configuration may use, so that every call of a provider entry's key goes
//! through the proxy the configuration names for it (decision record 0017).
//!
//! [`Clients::build`] resolves the user names and passwords of the proxies,
//! and is the only place that does. Nothing it returns shows one: a proxy is
//! known by its name.

use std::collections::BTreeMap;
use std::fmt;

use reqwest::Proxy;
use url::Url;

use crate::config::{Config, ProxyConfig, ProxyRoute, ProxyUser, SecretRef, SecretSource};
use crate::speech::{Credential, ProviderError, http_client, provider_client};

/// The HTTP clients of a configuration: one that goes by the environment,
/// one that uses no proxy, and one for each `[proxies.<name>]`.
///
/// Cloning it is cheap, because a client is shared by its clones. Its
/// `Debug` output shows the names of the proxies only.
#[derive(Clone)]
pub struct Clients {
    environment: reqwest::Client,
    direct: reqwest::Client,
    named: BTreeMap<String, reqwest::Client>,
}

/// Why the clients of a configuration could not be built.
#[derive(Debug, Clone, thiserror::Error)]
pub enum OutboundError {
    /// A user name or a password of a proxy is not set. It prints the names
    /// of the proxy and of the variable or key.
    #[error("proxy `{proxy}`: {}", .secret.missing())]
    SecretNotSet {
        /// The name of the proxy.
        proxy: String,
        /// What is not set.
        secret: SecretRef,
    },
    /// An HTTP client could not be built.
    #[error("{0}")]
    Client(ProviderError),
}

impl Clients {
    /// The clients of `config`, with the user names and passwords of its
    /// proxies read from `env`.
    ///
    /// # Errors
    ///
    /// Returns every user name and password that is not set, as
    /// [`OutboundError::SecretNotSet`], or the first client that could not be
    /// built, as [`OutboundError::Client`]. No message holds a secret or the
    /// address of a proxy.
    pub fn build(config: &Config, env: &dyn SecretSource) -> Result<Self, Vec<OutboundError>> {
        let mut unset = Vec::new();
        let mut ready = Vec::new();
        for (name, proxy) in &config.proxies {
            let mut resolve = |secret: &SecretRef| {
                let found = secret.resolve(env).ok();
                if found.is_none() {
                    unset.push(OutboundError::SecretNotSet {
                        proxy: name.clone(),
                        secret: secret.clone(),
                    });
                }
                found
            };
            let username = proxy.username.as_ref().and_then(|username| match username {
                ProxyUser::Plain(name) => Some(Credential::new(name.clone())),
                ProxyUser::Secret(secret) => resolve(secret),
            });
            let password = proxy.password.as_ref().and_then(&mut resolve);
            ready.push((name, proxy, username, password));
        }
        if !unset.is_empty() {
            return Err(unset);
        }
        let failed = |error| vec![OutboundError::Client(error)];
        let named = ready
            .into_iter()
            .map(|(name, proxy, username, password)| {
                let client = through(proxy, username.as_ref(), password.as_ref())?;
                Ok((name.clone(), client))
            })
            .collect::<Result<_, _>>()
            .map_err(failed)?;
        Ok(Self {
            environment: http_client().map_err(failed)?,
            direct: provider_client(reqwest::Client::builder().no_proxy()).map_err(failed)?,
            named,
        })
    }

    /// The client of `route`. `None` when it names a proxy these clients were
    /// not built with, which no route of their own configuration does.
    #[must_use]
    pub fn get(&self, route: ProxyRoute<'_>) -> Option<&reqwest::Client> {
        match route {
            ProxyRoute::Environment => Some(&self.environment),
            ProxyRoute::Direct => Some(&self.direct),
            ProxyRoute::Named(name) => self.named.get(name),
        }
    }
}

impl fmt::Debug for Clients {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Clients")
            .field("proxies", &self.named.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// A client whose every call goes through `proxy`. The environment is not
/// asked, `NO_PROXY` included.
fn through(
    proxy: &ProxyConfig,
    username: Option<&Credential>,
    password: Option<&Credential>,
) -> Result<reqwest::Client, ProviderError> {
    let address = dialled(&proxy.url);
    let not_built = |_| ProviderError::new(crate::speech::ErrorKind::Transport, NOT_BUILT);
    let mut through = Proxy::all(address).map_err(not_built)?;
    if let Some(username) = username {
        let password = password.map_or("", Credential::expose);
        through = through.basic_auth(username.expose(), password);
    }
    provider_client(reqwest::Client::builder().proxy(through))
}

/// The message for a proxy reqwest does not take.
const NOT_BUILT: &str = "the HTTP client of a proxy could not be built";

/// The address reqwest is given for the proxy at `url`. It takes `socks5` to
/// mean that names are looked up here, and `socks5h` that the proxy looks
/// them up, which is what speakmux means.
fn dialled(url: &Url) -> String {
    match url.as_str().strip_prefix("socks5://") {
        Some(rest) => format!("socks5h://{rest}"),
        None => url.as_str().to_owned(),
    }
}
