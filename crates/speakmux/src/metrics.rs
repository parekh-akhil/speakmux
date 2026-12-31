//! `speakmux metrics`: the numbers of the gateway for the owner's own
//! monitoring.

use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};
use speakmux_core::config::ConfigFiles;

use crate::gateway::Gateway;
use crate::outcome::{pretty, run as run_command, say};
use crate::{home, provider};

/// The admin API's answer about the metrics.
const METRICS: &str = "/metrics";

/// The start of a key that reads the metrics, which tells it from that of an
/// app.
const KEY_PREFIX: &str = "smxmetrics_";

/// What an owner has to know who has no key for the metrics.
const BEHIND_A_PROXY: &str = "a web server on this computer that passes every path on, such as \
                              nginx, can open them to everyone: make a key, or let it pass on \
                              only `/v1` and `/health`";

/// Prints whether the metrics are on, who may read them and where they are
/// sent, as JSON with `as_json`.
pub fn status(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let gateway = Gateway::open(config).await?;
        let settings = gateway.get(METRICS).await?;
        if as_json {
            say(&pretty(&settings));
        } else {
            say(&described(&settings, gateway.url()));
        }
        Ok(ExitCode::SUCCESS)
    })
}

/// Turns the metrics on or off.
pub fn turn(config: &Path, on: bool) -> ExitCode {
    run_command(async {
        home::make(config)?;
        let gateway = Gateway::open(config).await?;
        gateway
            .change(&[json!({ "op": "metrics", "on": on })])
            .await?;
        if on {
            say(&described(&gateway.get(METRICS).await?, gateway.url()));
        } else {
            say("The metrics are off. Nothing is counted for them, answered or sent.");
        }
        Ok(ExitCode::SUCCESS)
    })
}

/// Makes a key that reads the metrics from other computers and shows it
/// once, or with `remove`, takes the key back.
pub fn key(config: &Path, remove: bool) -> ExitCode {
    run_command(async {
        home::make(config)?;
        let gateway = Gateway::open(config).await?;
        if remove {
            gateway
                .change(&[json!({ "op": "metrics_key", "key": null })])
                .await?;
            say("The key is removed. The metrics are answered only on this computer.");
            return Ok(ExitCode::SUCCESS);
        }
        let secrets = ConfigFiles::at(config)
            .secrets()
            .map_err(|error| error.to_string())?;
        let value = new_key()?;
        let name = provider::free_name("METRICS", "_KEY", &secrets, &value);
        gateway
            .change(&[json!({
                "op": "metrics_key",
                "key": { "new_secret": { "name": name, "value": value } },
            })])
            .await?;
        say(&format!(
            "The key that reads the metrics, shown only now:\n\n  {value}\n\nA monitoring tool \
             sends it as `Authorization: Bearer`. It opens nothing else."
        ));
        Ok(ExitCode::SUCCESS)
    })
}

/// 32 random bytes as hexadecimal digits, after [`KEY_PREFIX`].
fn new_key() -> Result<String, String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| "the system gave no random numbers for a key".to_owned())?;
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{KEY_PREFIX}{digits}"))
}

/// `settings`, the answer of the admin API, in words. `url` is the start of
/// the gateway's address.
fn described(settings: &Value, url: &str) -> String {
    if settings["enabled"] != true {
        return "The metrics are off. `speakmux metrics on` turns them on.".to_owned();
    }
    let path = settings["path"].as_str().unwrap_or_default();
    let mut lines = vec![
        "The metrics are on.".to_owned(),
        format!("  Read at    {url}{path}"),
        match settings["key"].as_str() {
            Some(key) => format!("  By         who sends the key {key}"),
            None => "  By         programs on this computer; `speakmux metrics key` makes a key \
                     for others"
                .to_owned(),
        },
    ];
    if settings["key"].is_null() {
        lines.push(format!("  Note       {BEHIND_A_PROXY}"));
    }
    let otlp = &settings["otlp"];
    if let Some(endpoint) = otlp["endpoint"].as_str() {
        lines.push(format!(
            "  Sent to    {endpoint} every {} seconds",
            otlp["interval_seconds"]
        ));
        if let Some(problem) = otlp["problem"].as_str() {
            lines.push(format!("  Problem    the last sending failed: {problem}"));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_new_each_time_and_tells_what_it_is() {
        let keys = [new_key().unwrap(), new_key().unwrap()];
        assert_ne!(keys[0], keys[1]);
        for key in keys {
            assert!(key.starts_with(KEY_PREFIX));
            assert_eq!(key.len(), KEY_PREFIX.len() + 64);
        }
    }

    #[test]
    fn what_is_on_is_said_in_words() {
        let url = "http://127.0.0.1:8080";
        let off = json!({ "enabled": false, "path": "/metrics", "key": null, "otlp": null });
        assert_eq!(
            described(&off, url),
            "The metrics are off. `speakmux metrics on` turns them on."
        );
        let on = json!({
            "enabled": true,
            "path": "/metrics",
            "key": "secret:METRICS_KEY",
            "otlp": {
                "endpoint": "http://127.0.0.1:4318/",
                "interval_seconds": 60,
                "problem": "it could not be reached",
            },
        });
        assert_eq!(
            described(&on, url),
            "The metrics are on.\n  \
               Read at    http://127.0.0.1:8080/metrics\n  \
               By         who sends the key secret:METRICS_KEY\n  \
               Sent to    http://127.0.0.1:4318/ every 60 seconds\n  \
               Problem    the last sending failed: it could not be reached"
        );
    }
}
