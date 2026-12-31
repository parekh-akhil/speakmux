//! `speakmux voice`: voices made from a recording of someone, made, listed
//! and deleted.

use std::path::Path;
use std::process::ExitCode;

use reqwest::Method;
use reqwest::multipart::{Form, Part};
use serde_json::Value;

use crate::ask;
use crate::gateway::Gateway;
use crate::outcome::{pretty, run as run_command, say};
use crate::tools::answered;

/// Where the admin API has them.
const VOICES: &str = "/cloned-voices";

/// Makes the voice `name` from the recording `clip` at `service`, or at the
/// only one that can. Unless `agreed`, it asks whether the speaker agreed.
pub fn clone(
    config: &Path,
    name: &str,
    clip: &Path,
    service: Option<&str>,
    agreed: bool,
) -> ExitCode {
    run_command(async {
        let audio = std::fs::read(clip).map_err(|error| format!("{}: {error}", clip.display()))?;
        let file = clip.file_name().unwrap_or_default().to_string_lossy();
        let gateway = Gateway::running(config).await?;
        let question = "The recording goes to the service, which makes a voice that can say \
                        anything.\nDid the person in it agree to that?";
        if !agreed && !ask::yes(question, false, "`--speaker-agreed`")? {
            say("No voice was made, and nothing was sent.");
            return Ok(ExitCode::SUCCESS);
        }
        let mut form = Form::new()
            .part("file", Part::bytes(audio).file_name(file.into_owned()))
            .text("name", name.to_owned())
            .text("speaker_agreed", "true");
        if let Some(service) = service {
            form = form.text("service", service.to_owned());
        }
        let request = gateway.request(Method::POST, VOICES)?.multipart(form);
        let made: Value = answered(request)
            .await?
            .json()
            .await
            .map_err(|_| "the answer broke off".to_owned())?;
        let (name, model) = (word(&made, "name"), word(&made, "model"));
        say(&format!(
            "The voice {name} is ready. Speak with it:\n  \
             speakmux say \"Hello\" --out hello.wav --model {model} --voice \"{name}\""
        ));
        Ok(ExitCode::SUCCESS)
    })
}

/// Lists the voices, and which services can make one.
pub fn list(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let list = Gateway::open(config).await?.get(VOICES).await?;
        say(&if as_json {
            pretty(&list)
        } else {
            list_text(&list)
        });
        Ok(ExitCode::SUCCESS)
    })
}

fn list_text(list: &Value) -> String {
    let voices: Vec<&Value> = items(list, "voices").collect();
    if !voices.is_empty() {
        let width = voices
            .iter()
            .map(|voice| word(voice, "name").chars().count());
        let width = width.max().unwrap_or_default();
        let lines: Vec<String> = voices
            .iter()
            .map(|voice| {
                let speaks = voice["model"].as_str().map_or_else(
                    || format!("cannot be used: {} is gone", word(voice, "service")),
                    str::to_owned,
                );
                format!("{:width$}  {speaks}", word(voice, "name"))
            })
            .collect();
        return lines.join("\n");
    }
    if items(list, "services").next().is_none() {
        return "No provider in the settings makes a voice from a recording. Gnani does: \
                `speakmux provider add gnani`."
            .to_owned();
    }
    "There is no cloned voice yet. `speakmux voice clone NAME --file FILE` makes one.".to_owned()
}

/// Deletes the voice `name`, after a question unless `sure`. When more than
/// one service has it, `service` says whose.
pub fn delete(config: &Path, name: &str, service: Option<&str>, sure: bool) -> ExitCode {
    run_command(async {
        let list = Gateway::open(config).await?.get(VOICES).await?;
        let mut found = items(&list, "voices")
            .filter(|voice| word(voice, "name").to_lowercase() == name.to_lowercase())
            .filter(|voice| service.is_none_or(|service| word(voice, "service") == service));
        let id = match (found.next(), found.next()) {
            (Some(voice), None) => voice["id"].as_i64().unwrap_or_default(),
            (Some(_), Some(_)) => {
                return Err(format!(
                    "more than one service has a voice `{name}`; add `--service`"
                ));
            }
            (None, _) => {
                return Err(format!(
                    "there is no cloned voice `{name}`; `speakmux voice list` shows them"
                ));
            }
        };
        let question = format!("Delete the voice {name}? This cannot be undone.");
        if !sure && !ask::yes(&question, false, "`--yes`")? {
            say("Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
        // Not held while the question waits, so that a gateway may start.
        let gateway = Gateway::open(config).await?;
        gateway.delete(&format!("{VOICES}/{id}")).await?;
        say(&format!("The voice {name} is deleted."));
        Ok(ExitCode::SUCCESS)
    })
}

fn items<'a>(list: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    list[key].as_array().into_iter().flatten()
}

fn word<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}
