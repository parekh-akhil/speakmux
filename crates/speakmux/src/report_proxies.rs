//! `[proxies]` and `[network]` in the report of `speakmux check-config`: by
//! which way calls to providers leave.

use speakmux_core::config::{Config, NetworkConfig, ProxyConfig, ProxyUser, SecretSource};

use super::is_set;
use super::section::Lines;

/// The variables that name a proxy of the environment.
const VARIABLES: [&str; 6] = [
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
];

/// What the report says of a user name written in the file, which some proxy
/// services put a customer's number in.
const HIDDEN_USERNAME: &str = "username (set, not shown)";

/// `[proxies]`, each proxy with its address and what it needs, then
/// `[network]`, and which variables of `env` name a proxy that calls of this
/// configuration go through. No user name written in the file and no value of
/// a variable is shown.
pub(super) fn proxies(config: &Config, env: &dyn SecretSource, lines: &mut Lines) {
    lines.add(1, &format!("[proxies] ({})", config.proxies.len()));
    for (name, proxy) in &config.proxies {
        let ProxyConfig {
            url,
            username,
            password,
        } = proxy;
        lines.add(2, &format!("{name}: {url}"));
        match username {
            Some(ProxyUser::Plain(_)) => lines.add(3, HIDDEN_USERNAME),
            Some(ProxyUser::Secret(reference)) => {
                lines.add(3, &format!("username {}", is_set(reference, env)));
            }
            None => {}
        }
        if let Some(password) = password {
            lines.add(3, &format!("password {}", is_set(password, env)));
        }
    }
    let NetworkConfig { proxy } = &config.network;
    lines.add(1, "[network]");
    match proxy {
        Some(proxy) => lines.add(2, &format!("proxy = {:?}", proxy.name())),
        None => lines.add(2, "proxy not set: a proxy the environment names is used"),
    }
    if !config.uses_environment_proxy() {
        return;
    }
    for variable in VARIABLES {
        if env.is_set(variable) {
            lines.add(3, &format!("{variable} is set"));
        }
    }
}
