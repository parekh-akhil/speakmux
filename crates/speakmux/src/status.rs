//! `speakmux status`: whether a gateway runs with a settings file, where,
//! and whether anything is wrong.

use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::gateway::{Gateway, NOT_RUNNING, cannot_look, unreachable};
use crate::outcome::{run as run_command, say};
use crate::running::{RunNote, Seen, look, now};

/// The exit code when no gateway runs, as `systemctl status` has it.
pub const STOPPED: u8 = 3;

/// Prints the state of the gateway that runs with the settings file
/// `config`, as JSON with `as_json`. Exit code 0 when it runs and answers,
/// [`STOPPED`] when none runs, 1 when that cannot be found out.
pub fn run(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let note = match look(config).map_err(|error| cannot_look(config, &error))? {
            Seen::Stopped(crashed) => {
                say(&stopped(config, crashed.is_some(), as_json));
                return Ok(ExitCode::from(STOPPED));
            }
            Seen::Running(note) => note.ok_or_else(|| unreachable(config))?,
        };
        let Some(reach) = note.reach.clone() else {
            say(&starting(config, &note, as_json));
            return Ok(ExitCode::SUCCESS);
        };
        let gateway = Gateway::at(reach)?;
        let answers = async {
            let status = gateway.get("/status").await?;
            let services = gateway.get("/services").await?;
            let problems = gateway.get("/problems").await?;
            Ok::<_, String>((status, services, problems))
        };
        let (status, services, problems) = answers
            .await
            .map_err(|problem| format!("speakmux runs (process {}), but {problem}", note.pid))?;
        let found = Found {
            config,
            url: gateway.url(),
            note: &note,
            status: &status,
            services: &services,
            problems: &problems,
        };
        say(&if as_json { found.json() } else { found.text() });
        Ok(ExitCode::SUCCESS)
    })
}

/// What is printed when no gateway runs.
fn stopped(config: &Path, crashed: bool, as_json: bool) -> String {
    let settings = config.display().to_string();
    if as_json {
        return pretty(&json!({
            "state": "stopped",
            "ended_unexpectedly": crashed,
            "settings": settings,
        }));
    }
    let crashed = if crashed {
        "\nThe last one ended unexpectedly: it was cut off, or it crashed."
    } else {
        ""
    };
    format!("{NOT_RUNNING}{crashed}\n  Settings   {settings}")
}

/// What is printed while a gateway does not answer yet.
fn starting(config: &Path, note: &RunNote, as_json: bool) -> String {
    let settings = config.display().to_string();
    if as_json {
        return pretty(&json!({
            "state": "starting",
            "pid": note.pid,
            "settings": settings,
        }));
    }
    format!("speakmux is starting.\n  Settings   {settings}")
}

/// A gateway that runs, and what its admin API said.
struct Found<'a> {
    config: &'a Path,
    url: String,
    note: &'a RunNote,
    status: &'a Value,
    services: &'a Value,
    problems: &'a Value,
}

impl Found<'_> {
    /// The names of the providers, in order.
    fn providers(&self) -> Vec<&str> {
        let services = self.services.as_array().into_iter().flatten();
        services
            .filter_map(|service| service["name"].as_str())
            .collect()
    }

    /// What is wrong or waits for the user, one sentence each.
    fn notices(&self) -> Vec<String> {
        let mut notices = Vec::new();
        if self.note.version != env!("CARGO_PKG_VERSION") {
            notices.push(format!(
                "It runs version {}, and this command is version {}: stop it and start it again \
                 to use the new one.",
                self.note.version,
                env!("CARGO_PKG_VERSION")
            ));
        }
        if self.problems["changed"] == true {
            notices.push(
                "The settings file was changed by hand since it started. Use Reload on the web \
                 page, or stop it and start it again."
                    .to_owned(),
            );
        }
        for problem in self.problems["problems"].as_array().into_iter().flatten() {
            let message = problem["message"].as_str().unwrap_or_default();
            notices.push(match problem["line"].as_u64() {
                Some(line) => format!("Settings file, line {line}: {message}"),
                None => format!("Settings file: {message}"),
            });
        }
        for unset in self.problems["unset"].as_array().into_iter().flatten() {
            let name = unset.as_str().unwrap_or_default();
            notices.push(format!("The key `{name}` is named and has no value."));
        }
        for warning in self.problems["warnings"].as_array().into_iter().flatten() {
            let message = warning["message"].as_str().unwrap_or_default();
            notices.push(format!("Warning: {message}"));
        }
        notices
    }

    fn json(&self) -> String {
        pretty(&json!({
            "state": "running",
            "url": self.url,
            "base_url": format!("{}/v1", self.url),
            "pid": self.note.pid,
            "version": self.note.version,
            "started_at": self.note.started_at,
            "settings": self.config.display().to_string(),
            "providers": self.providers(),
            "routes": self.status["routes"],
            "notices": self.notices(),
        }))
    }

    fn text(&self) -> String {
        let providers = match self.providers() {
            names if names.is_empty() => "none yet".to_owned(),
            names => names.join(", "),
        };
        let up = lasted(now().saturating_sub(self.note.started_at));
        let mut text = format!(
            "speakmux is running at {}\n  \
             Base URL   {}/v1\n  \
             Web page   {}/\n  \
             Running    for {up}, version {}, process {}\n  \
             Providers  {providers}\n  \
             Routes     {}\n  \
             Settings   {}",
            self.url,
            self.url,
            self.url,
            self.note.version,
            self.note.pid,
            self.status["routes"].as_u64().unwrap_or_default(),
            self.config.display(),
        );
        for notice in self.notices() {
            // Writing to a String does not fail.
            let _ = write!(text, "\n- {notice}");
        }
        text
    }
}

fn pretty(value: &Value) -> String {
    format!("{value:#}")
}

/// `seconds` in its two largest units, such as `2 h 5 min`.
fn lasted(seconds: u64) -> String {
    let (days, hours) = (seconds / 86_400, seconds / 3_600 % 24);
    let (minutes, rest) = (seconds / 60 % 60, seconds % 60);
    match (days, hours, minutes) {
        (0, 0, 0) => format!("{rest} s"),
        (0, 0, _) => format!("{minutes} min"),
        (0, _, _) => format!("{hours} h {minutes} min"),
        _ => format!("{days} d {hours} h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> RunNote {
        RunNote {
            pid: 42,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            started_at: now(),
            reach: None,
        }
    }

    fn text(note: &RunNote, problems: &Value) -> String {
        Found {
            config: Path::new("config.toml"),
            url: "http://127.0.0.1:8080".to_owned(),
            note,
            status: &json!({ "routes": 2 }),
            services: &json!([{ "name": "deepgram" }, { "name": "groq" }]),
            problems,
        }
        .text()
    }

    #[test]
    fn a_gateway_with_nothing_wrong_has_no_notices() {
        let none = json!({ "changed": false, "problems": [], "warnings": [], "unset": [] });
        let text = text(&note(), &none);
        assert!(text.contains("Providers  deepgram, groq"), "{text}");
        assert!(
            text.contains("Base URL   http://127.0.0.1:8080/v1"),
            "{text}"
        );
        assert!(text.contains("Routes     2"), "{text}");
        assert!(!text.contains("\n- "), "{text}");
    }

    #[test]
    fn everything_wrong_is_a_notice() {
        let mut old = note();
        old.version = "0.0.0-old".to_owned();
        let problems = json!({
            "changed": true,
            "problems": [{ "message": "zq broken", "line": 7 }, { "message": "zq unreadable" }],
            "warnings": [{ "message": "zq unlisted" }],
            "unset": ["GROQ_API_KEY"],
        });
        let text = text(&old, &problems);
        for part in [
            "It runs version 0.0.0-old",
            "changed by hand",
            "line 7: zq broken",
            "Settings file: zq unreadable",
            "Warning: zq unlisted",
            "`GROQ_API_KEY` is named",
        ] {
            assert!(text.contains(part), "`{part}` in {text}");
        }
        assert_eq!(text.matches("\n- ").count(), 6, "{text}");
    }

    #[test]
    fn a_time_is_shown_in_its_largest_units() {
        for (seconds, shown) in [
            (5, "5 s"),
            (65, "1 min"),
            (7_500, "2 h 5 min"),
            (90_000, "1 d 1 h"),
        ] {
            assert_eq!(lasted(seconds), shown);
        }
    }
}
