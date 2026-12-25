//! `speakmux proxy`: the outbound proxies of the gateway and what goes
//! through them.

use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};
use speakmux_core::config::{ConfigFiles, DIRECT};

use crate::gateway::Gateway;
use crate::outcome::{pretty, run as run_command, say};
use crate::provider::{self, KeyFrom};
use crate::{ask, home};

/// The admin API's list of proxies.
const PROXIES: &str = "/proxies";

/// What `proxy add` was given.
pub struct Given {
    pub name: String,
    pub url: String,
    pub username: Option<String>,
    pub password: KeyFrom,
}

/// Adds a proxy to the settings file `config`, which is made when there is
/// none. Nothing goes through it until something names it.
pub fn add(config: &Path, given: Given) -> ExitCode {
    run_command(async {
        let password = match (&given.username, &given.password) {
            (Some(_), from) => password(from)?,
            (None, KeyFrom::Asked) => None,
            (None, KeyFrom::Piped | KeyFrom::Variable(_)) => {
                return Err("a password needs a user name; add `--username`".to_owned());
            }
        };
        home::make(config, home::PORT)?;
        let gateway = Gateway::open(config).await?;
        let secrets = ConfigFiles::at(config)
            .secrets()
            .map_err(|error| error.to_string())?;
        let password = password.map(|value| {
            let name = provider::free_name(&given.name, "_PROXY_PASSWORD", &secrets, &value);
            json!({ "new_secret": { "name": name, "value": value } })
        });
        gateway
            .change(&[json!({
                "op": "add_proxy",
                "name": given.name,
                "url": given.url,
                "username": given.username,
                "password": password,
            })])
            .await?;
        say(&format!(
            "The proxy {name} is added. Nothing goes through it yet: `speakmux proxy use {name}` \
             sends the calls to every provider through it.",
            name = given.name
        ));
        Ok(ExitCode::SUCCESS)
    })
}

/// The password that goes with a user name, when there is one.
fn password(from: &KeyFrom) -> Result<Option<String>, String> {
    let value = match from {
        KeyFrom::Piped => ask::piped()?,
        KeyFrom::Variable(name) => provider::variable(name)?,
        KeyFrom::Asked => ask::hidden(
            "Its password, not shown (Enter if it needs none):",
            "`--password-stdin` or `--password-env NAME`",
        )?,
    };
    Ok((!value.is_empty()).then_some(value))
}

/// Prints the proxies and what goes through each, as JSON with `as_json`.
pub fn list(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let gateway = Gateway::open(config).await?;
        let settings = gateway.get(PROXIES).await?;
        if as_json {
            say(&pretty(&settings));
            return Ok(ExitCode::SUCCESS);
        }
        say(&listed(&settings, &gateway.get("/services").await?));
        Ok(ExitCode::SUCCESS)
    })
}

/// The proxies of `settings`, and which of `services` name one.
fn listed(settings: &Value, services: &Value) -> String {
    let mut parts: Vec<String> = items(&settings["proxies"]).map(described).collect();
    if parts.is_empty() {
        parts.push("There is no proxy yet. `speakmux proxy add` adds one.".to_owned());
    }
    let mut ways = vec![match settings["network"].as_str() {
        Some(DIRECT) => "Every provider is called directly.".to_owned(),
        Some(proxy) => format!("Every provider is called through {proxy}."),
        None => match items(&settings["environment"]).next() {
            Some(_) => format!(
                "Every provider is called through the proxy of the environment ({}).",
                items(&settings["environment"])
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            None => "Every provider is called directly, unless the environment of the gateway \
                     names a proxy."
                .to_owned(),
        },
    }];
    for service in items(services) {
        let name = service["name"].as_str().unwrap_or_default();
        if let Some(proxy) = service["proxy"].as_str() {
            ways.push(format!("  except {name}: {}", way(proxy)));
        }
        for key in items(&service["keys"]) {
            if let (Some(key), Some(proxy)) = (key["name"].as_str(), key["proxy"].as_str()) {
                ways.push(format!("  except the key {key} of {name}: {}", way(proxy)));
            }
        }
    }
    parts.push(ways.join("\n"));
    parts.join("\n\n")
}

fn items(list: &Value) -> impl Iterator<Item = &Value> {
    list.as_array().into_iter().flatten()
}

fn described(proxy: &Value) -> String {
    let mut text = format!(
        "{}\n  Address    {}",
        proxy["name"].as_str().unwrap_or_default(),
        proxy["url"].as_str().unwrap_or_default()
    );
    match (
        proxy["has_username"] == true,
        proxy["password"].as_str().is_some(),
    ) {
        (true, true) => text.push_str("\n  Signs in   with a user name and a password"),
        (true, false) => text.push_str("\n  Signs in   with a user name"),
        _ => {}
    }
    if proxy["password_in_clear"] == true {
        text.push_str("\n  Note       the password crosses the network to it unencrypted");
    }
    text
}

fn way(proxy: &str) -> String {
    if proxy == DIRECT {
        "directly".to_owned()
    } else {
        format!("through {proxy}")
    }
}

/// What `proxy use` was given.
pub struct Use {
    /// The proxy, `direct`, or none to say nothing more there.
    pub proxy: Option<String>,
    pub provider: Option<String>,
    /// One key of the provider, by its name.
    pub key: Option<String>,
}

/// Chooses what the calls to every provider, to one, or with one of its keys
/// go through.
pub fn choose(config: &Path, chosen: &Use) -> ExitCode {
    run_command(async {
        let gateway = Gateway::open(config).await?;
        let proxy = &chosen.proxy;
        let (change, whose) = match (&chosen.provider, &chosen.key) {
            (None, _) => (
                json!({ "op": "network_proxy", "proxy": proxy }),
                "Every provider".to_owned(),
            ),
            (Some(provider), None) => (
                json!({ "op": "service_proxy", "service": provider, "proxy": proxy }),
                provider.clone(),
            ),
            (Some(provider), Some(key)) => {
                let services = gateway.get("/services").await?;
                let reference = provider::key_reference(&services, provider, key)?;
                (
                    json!({
                        "op": "key_proxy", "service": provider, "key": reference, "proxy": proxy,
                    }),
                    format!("{provider}, with the key {key},"),
                )
            }
        };
        gateway.change(&[change]).await?;
        let now = match (proxy.as_deref(), &chosen.provider) {
            (Some(proxy), _) => way(proxy),
            (None, None) => {
                "directly, or through the proxy of the environment when it names one".to_owned()
            }
            (None, Some(_)) => "as every other provider".to_owned(),
        };
        let test = chosen
            .provider
            .as_ref()
            .map_or_else(String::new, |provider| format!(" {provider}"));
        say(&format!(
            "{whose} is now called {now}.\n`speakmux provider test{test}` tries it, at no cost."
        ));
        Ok(ExitCode::SUCCESS)
    })
}

/// Removes the proxy `name`, after a question unless `sure`. One that
/// anything uses stays.
pub fn remove(config: &Path, name: &str, sure: bool) -> ExitCode {
    run_command(async {
        let settings = Gateway::open(config).await?.get(PROXIES).await?;
        if !items(&settings["proxies"]).any(|proxy| proxy["name"] == name) {
            return Err(format!(
                "there is no proxy `{}`; `speakmux proxy list` shows them",
                name.escape_debug()
            ));
        }
        if !sure && !ask::yes(&format!("Remove the proxy {name}?"), false, "`--yes`")? {
            say("Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
        // Opened again: nothing is held while the question waits.
        let gateway = Gateway::open(config).await?;
        gateway
            .change(&[json!({ "op": "remove_proxy", "name": name })])
            .await?;
        say(&format!(
            "The proxy {name} is removed. A password of it stays in `secrets.toml` until you take \
             it out."
        ));
        Ok(ExitCode::SUCCESS)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_says_how_every_provider_is_called() {
        let settings = |network: Value, environment: Value| {
            json!({
                "proxies": [{
                    "name": "office", "url": "http://proxy.example:3128/", "has_username": true,
                    "password": "secret:X", "password_in_clear": true,
                }],
                "network": network,
                "environment": environment,
            })
        };
        let services = json!([
            { "name": "groq", "proxy": null, "keys": [{ "name": "GROQ_2", "proxy": "office" }] },
            { "name": "local", "proxy": "direct", "keys": [{ "name": "L", "proxy": null }] },
        ]);

        let text = listed(&settings(json!("office"), json!([])), &services);

        assert_eq!(
            text,
            "office\n  Address    http://proxy.example:3128/\n  \
             Signs in   with a user name and a password\n  \
             Note       the password crosses the network to it unencrypted\n\n\
             Every provider is called through office.\n  \
             except the key GROQ_2 of groq: through office\n  \
             except local: directly"
        );
        let none = listed(&settings(Value::Null, json!([])), &json!([]));
        assert!(none.contains("unless the environment"), "{none}");
        let some = listed(&settings(Value::Null, json!(["HTTPS_PROXY"])), &json!([]));
        assert!(some.contains("of the environment (HTTPS_PROXY)."), "{some}");
    }
}
