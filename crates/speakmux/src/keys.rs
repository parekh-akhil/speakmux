//! `speakmux key`: the keys that apps use for this gateway.

use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::gateway::Gateway;
use crate::outcome::{ago, pretty, run as run_command, say};
use crate::{ask, home};

/// The admin API's list of access keys.
const KEYS: &str = "/access-keys";

/// Makes a key for the app `name` and prints it, once.
pub fn create(config: &Path, name: &str) -> ExitCode {
    run_command(async {
        home::make(config, home::PORT)?;
        let gateway = Gateway::open(config).await?;
        let secret = make(&gateway, name).await?;
        say(&format!(
            "The key for {name}, shown only now:\n\n    {secret}\n\n\
             The app needs it as its API key, with the base URL {}/v1",
            gateway.url()
        ));
        Ok(ExitCode::SUCCESS)
    })
}

/// A new key for the app `name`.
///
/// # Errors
///
/// The one problem: the name is taken, for example.
pub async fn make(gateway: &Gateway, name: &str) -> Result<String, String> {
    let made = gateway.post(KEYS, Some(&json!({ "name": name }))).await?;
    let secret = made["secret"].as_str();
    secret
        .map(str::to_owned)
        .ok_or_else(|| "the gateway made no key".to_owned())
}

/// Prints the keys: their names and last characters, never a key.
pub fn list(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let list = Gateway::open(config).await?.get(KEYS).await?;
        say(&if as_json { pretty(&list) } else { text(&list) });
        Ok(ExitCode::SUCCESS)
    })
}

fn text(list: &Value) -> String {
    let keys: Vec<&Value> = list["keys"].as_array().into_iter().flatten().collect();
    let mut lines: Vec<String> = Vec::new();
    let width = keys.iter().map(|key| name_of(key).chars().count()).max();
    for key in &keys {
        let used = key["last_used_at"]
            .as_u64()
            .map_or("not used yet".to_owned(), |at| format!("used {}", ago(at)));
        let off = if key["on"] == false {
            ", turned off"
        } else {
            ""
        };
        let passes = if key["pass_through"] == true {
            ", may use pass-through"
        } else {
            ""
        };
        lines.push(format!(
            "{:width$}  ...{}  {used}{off}{passes}",
            name_of(key),
            key["last_four"].as_str().unwrap_or_default(),
            width = width.unwrap_or_default(),
        ));
    }
    for key in list["file_keys"].as_array().into_iter().flatten() {
        let key = key.as_str().unwrap_or_default();
        lines.push(format!("{key}  from the settings file"));
    }
    if lines.is_empty() {
        lines.push("No app has a key yet. `speakmux key create NAME` makes one.".to_owned());
    }
    if list["required"] == false {
        lines.push(
            "Apps on this computer need no key: `enabled` in `[server.auth]` is off.".to_owned(),
        );
    }
    lines.join("\n")
}

fn name_of(key: &Value) -> &str {
    key["name"].as_str().unwrap_or_default()
}

/// The number of the key of the app `name`.
async fn number(gateway: &Gateway, name: &str) -> Result<i64, String> {
    let list = gateway.get(KEYS).await?;
    let mut keys = list["keys"].as_array().into_iter().flatten();
    keys.find(|key| name_of(key).to_lowercase() == name.to_lowercase())
        .and_then(|key| key["id"].as_i64())
        .ok_or_else(|| format!("no app has a key named `{name}`; `speakmux key list` shows them"))
}

/// Says whether the key of the app `name` may call a provider's own API.
pub fn passthrough(config: &Path, name: &str, on: bool) -> ExitCode {
    run_command(async {
        let gateway = Gateway::open(config).await?;
        let id = number(&gateway, name).await?;
        let change = json!({ "pass_through": on });
        gateway.patch(&format!("{KEYS}/{id}"), &change).await?;
        say(&if on {
            format!(
                "The key of {name} may use pass-through, for each provider that has it on.\n\
                 `speakmux provider passthrough PROVIDER speech` turns it on for one."
            )
        } else {
            format!("The key of {name} may no longer use pass-through.")
        });
        Ok(ExitCode::SUCCESS)
    })
}

/// Deletes the key of the app `name`, after a question unless `sure`.
pub fn remove(config: &Path, name: &str, sure: bool) -> ExitCode {
    run_command(async {
        let id = number(&Gateway::open(config).await?, name).await?;
        let question = format!("Remove the key of {name}? Its app is refused from then on.");
        if !sure && !ask::yes(&question, false, "`--yes`")? {
            say("Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
        // Not held while the question waits, so that a gateway may start.
        let gateway = Gateway::open(config).await?;
        gateway.delete(&format!("{KEYS}/{id}")).await?;
        say(&format!("The key of {name} is removed."));
        Ok(ExitCode::SUCCESS)
    })
}
