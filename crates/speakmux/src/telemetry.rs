//! `speakmux telemetry`: the usage counts for the speakmux project, off
//! unless the owner turns them on.

use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::gateway::Gateway;
use crate::outcome::{pretty, run as run_command, say};
use crate::{ask, home};

/// The admin API's answer about the usage counts.
const TELEMETRY: &str = "/telemetry";

/// What every place that asks says of a report.
const ABOUT: &str =
    "One report a week. This is all of it, with your numbers of the last seven days:";

/// What is never in one.
const NEVER: &str = "No text, audio, key, name or address is in it, and no number that stays the same. Every \
                     field: https://github.com/parekh-akhil/speakmux/blob/main/docs/telemetry.md";

/// Prints what a report would say and the last one that was sent, as JSON
/// with `as_json`.
pub fn show(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let settings = Gateway::open(config).await?.get(TELEMETRY).await?;
        if as_json {
            say(&pretty(&settings));
        } else {
            say(&described(&settings));
        }
        Ok(ExitCode::SUCCESS)
    })
}

/// Turns the usage counts on, after showing what will be sent, or off.
pub fn turn(config: &Path, on: bool) -> ExitCode {
    run_command(async {
        home::make(config)?;
        let gateway = Gateway::open(config).await?;
        if !on {
            save(&gateway, false).await?;
            say("The usage counts are off. Nothing is made or sent.");
            return Ok(ExitCode::SUCCESS);
        }
        let settings = gateway.get(TELEMETRY).await?;
        if let Some(reason) = held(&settings) {
            return Err(format!("nothing was turned on: {reason}"));
        }
        save(&gateway, true).await?;
        say(&format!(
            "{ABOUT}\n\n{}\n\n{NEVER}\n\nThe usage counts are on, thank you. The first report is \
             about the first whole week from now on. `speakmux telemetry off` turns them off.",
            pretty(&settings["report"])
        ));
        Ok(ExitCode::SUCCESS)
    })
}

/// Asks once whether the counts may be sent, in a gateway that can send them
/// and whose owner has not said either yet. Pressing Enter means no.
///
/// What goes wrong is said and is no error: `setup` shows the key of the app
/// after this, once, and has to get there. An older gateway that still runs
/// does not know the question.
pub async fn offer(config: &Path) {
    if let Err(problem) = ask_once(config).await {
        ask::show(&format!(
            "\nThe question about usage counts was left out, and they stay as they are: {problem}\n"
        ));
    }
}

async fn ask_once(config: &Path) -> Result<(), String> {
    let gateway = Gateway::open(config).await?;
    let settings = gateway.get(TELEMETRY).await?;
    if settings["decided"] == true || held(&settings).is_some() {
        return Ok(());
    }
    ask::show(&format!(
        "\nWill you tell the speakmux project that you use it? {ABOUT}\n\n{}\n\n{NEVER}\n",
        pretty(&settings["report"])
    ));
    let on = ask::yes("Send it once a week?", false, "`--yes`")?;
    save(&gateway, on).await
}

async fn save(gateway: &Gateway, on: bool) -> Result<(), String> {
    let change = json!({ "op": "telemetry", "on": on });
    gateway.change(&[change]).await.map(drop)
}

/// Why no report can be sent, in words, when `settings` says that none can.
fn held(settings: &Value) -> Option<&'static str> {
    match settings["held"].as_str()? {
        "no_address" => Some(
            "this version of speakmux has no address to send usage counts to, so it sends none",
        ),
        "do_not_track" => Some("DO_NOT_TRACK is set in the environment of the gateway"),
        "no_usage_log" => Some(
            "the counts come from the usage log, which is off or keeps fewer than 14 days: see \
             `[usage]` in the settings file",
        ),
        _ => Some("the gateway cannot send any"),
    }
}

/// `settings`, the answer of the admin API, in words.
fn described(settings: &Value) -> String {
    let state = match (settings["enabled"] == true, held(settings)) {
        (true, None) => "The usage counts are on.".to_owned(),
        (true, Some(reason)) => format!("The usage counts are on, but nothing is sent: {reason}."),
        (false, _) => "The usage counts are off. Nothing is made or sent.".to_owned(),
    };
    let mut text = format!(
        "{state}\n\n{ABOUT}\n\n{}\n\n{NEVER}",
        pretty(&settings["report"])
    );
    if let Some(week) = settings["next"]["week"].as_str() {
        text.push_str(&format!(
            "\n\nThe report of the week from {week} waits to be sent."
        ));
    }
    if let Some(report) = settings["sent"]["report"].as_str() {
        text.push_str(&format!("\n\nThe last one that was sent:\n\n{report}"));
    }
    text
}
