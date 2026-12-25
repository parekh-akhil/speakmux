//! `GET /admin/api/proxies`: the outbound proxies of the configuration and
//! what every call goes through. A service and each of its keys say in `GET
//! /services` which proxy they name.

use std::sync::Arc;

use axum::extract::State;
use axum::{Extension, Json};
use serde::Serialize;
use speakmux_core::config::{PROXY_VARIABLES, ProcessEnv, ProxyChoice, ProxyConfig, SecretSource};
use utoipa::ToSchema;

use crate::app::AppState;
use crate::live::Live;

/// The outbound proxies of the configuration.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProxySettings {
    /// The proxies, in the order of their names.
    pub proxies: Vec<ProxyItem>,
    /// What calls go through when nothing else names a proxy for them: the
    /// name of a proxy, or `direct` for none. Null when the file does not
    /// say, so a proxy of the environment is used.
    pub network: Option<String>,
    /// The variables of the environment that name a proxy, when calls go
    /// through it: empty when there are none, and when every service names
    /// its own way out.
    pub environment: Vec<&'static str>,
}

/// One outbound proxy. Never its password or its user name.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProxyItem {
    /// Its name in the file.
    pub name: String,
    /// Its address, which holds no user name and no password.
    pub url: String,
    /// Whether it has a user name.
    pub has_username: bool,
    /// Where its password is, when it has one: `env:NAME` or `secret:NAME`.
    pub password: Option<String>,
    /// Whether its password crosses the network to it unencrypted.
    pub password_in_clear: bool,
}

/// The outbound proxies.
#[utoipa::path(
    get,
    path = "/proxies",
    tag = "gateway",
    responses((status = 200, description = "The outbound proxies and what every call goes through", body = ProxySettings))
)]
pub(crate) async fn proxy_settings(
    State(state): State<AppState>,
    live: Option<Extension<Arc<Live>>>,
) -> Json<ProxySettings> {
    let live = live.map(|Extension(live)| live);
    let env: &(dyn SecretSource + Send + Sync) = match &live {
        Some(live) => live.env(),
        None => &ProcessEnv,
    };
    let config = state.config();
    let counts = config.uses_environment_proxy();
    Json(ProxySettings {
        proxies: config
            .proxies
            .iter()
            .map(|(name, proxy)| item(name, proxy))
            .collect(),
        network: config.network.proxy.as_ref().map(name_of),
        environment: PROXY_VARIABLES
            .into_iter()
            .filter(|variable| counts && env.is_set(variable))
            .collect(),
    })
}

fn item(name: &str, proxy: &ProxyConfig) -> ProxyItem {
    ProxyItem {
        name: name.to_owned(),
        url: proxy.url.to_string(),
        has_username: proxy.username.is_some(),
        password: proxy.password.as_ref().map(ToString::to_string),
        password_in_clear: proxy.password.is_some() && proxy.is_unencrypted(),
    }
}

/// The proxy a `proxy` field names, as the file writes it.
pub(crate) fn name_of(choice: &ProxyChoice) -> String {
    choice.name().to_owned()
}
