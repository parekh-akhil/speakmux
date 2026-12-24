//! `speakmux status`: whether a gateway runs with a settings file, where,
//! and whether anything is wrong.

use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::background::{AtSignIn, Manager, Service};
use crate::gateway::{Gateway, NOT_RUNNING, cannot_look, unreachable};
use crate::outcome::{lasted, pretty, run as run_command, say};
use crate::running::{RunNote, Seen, failure, look, now};

/// The exit code when no gateway runs, as `systemctl status` has it.
pub const STOPPED: u8 = 3;

/// Prints the state of the gateway that runs with the settings file
/// `config`, as JSON with `as_json`. Exit code 0 when it runs and answers,
/// [`STOPPED`] when none runs, 1 when that cannot be found out.
pub fn run(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let note = match look(config).map_err(|error| cannot_look(config, &error))? {
            Seen::Stopped(crashed) => {
                say(&stopped(
                    config,
                    crashed.is_some(),
                    at_sign_in(config),
                    as_json,
                ));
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
            url: gateway.url().to_owned(),
            note: &note,
            status: &status,
            services: &services,
            problems: &problems,
            at_sign_in: at_sign_in(config),
        };
        say(&if as_json { found.json() } else { found.text() });
        Ok(ExitCode::SUCCESS)
    })
}

/// What `speakmux` alone prints: how to set it up, or its state, and where
/// to read on.
pub fn first_look(config: &Path) -> ExitCode {
    let next = "\n`speakmux help` lists the commands.";
    if config.exists() {
        let code = run(config, false);
        say(next);
        return if code == ExitCode::from(STOPPED) {
            ExitCode::SUCCESS
        } else {
            code
        };
    }
    say(&format!(
        "speakmux is not set up yet. `speakmux setup` does it step by step.{next}"
    ));
    ExitCode::SUCCESS
}

/// Whether the gateway of `config` starts at sign-in.
fn at_sign_in(config: &Path) -> AtSignIn {
    Service::of(config).map_or(AtSignIn::NotOffered, |service| {
        Manager::found().at_sign_in(&service)
    })
}

/// [`AtSignIn`] in JSON: `null` where it is not offered.
fn at_sign_in_json(at_sign_in: AtSignIn) -> Value {
    match at_sign_in {
        AtSignIn::On => true.into(),
        AtSignIn::Off => false.into(),
        AtSignIn::NotOffered => Value::Null,
    }
}

/// The row of [`AtSignIn`], with a line end before it.
fn at_sign_in_row(at_sign_in: AtSignIn) -> &'static str {
    match at_sign_in {
        AtSignIn::On => "\n  Sign-in    starts when you sign in",
        AtSignIn::Off => "\n  Sign-in    does not start when you sign in",
        AtSignIn::NotOffered => "",
    }
}

/// What is printed when no gateway runs.
fn stopped(config: &Path, crashed: bool, at_sign_in: AtSignIn, as_json: bool) -> String {
    let settings = config.display().to_string();
    let failed = failure(config);
    if as_json {
        return pretty(&json!({
            "state": "stopped",
            "ended_unexpectedly": crashed,
            "start_failed": failed,
            "at_sign_in": at_sign_in_json(at_sign_in),
            "settings": settings,
        }));
    }
    let crashed = if crashed {
        "\nThe last one ended unexpectedly: it was cut off, or it crashed. \
         `speakmux logs` may say why."
    } else {
        ""
    };
    let failed = failed.map_or_else(String::new, |problems| {
        format!("\nThe last start failed:\n{}", problems.trim_end())
    });
    let sign_in = at_sign_in_row(at_sign_in);
    format!("{NOT_RUNNING}{crashed}{failed}\n  Settings   {settings}{sign_in}")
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
    at_sign_in: AtSignIn,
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
            "background": self.note.background,
            "at_sign_in": at_sign_in_json(self.at_sign_in),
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
        let place = if self.note.background {
            "in the background"
        } else {
            "in a terminal"
        };
        let mut text = format!(
            "speakmux is running at {}\n  \
             Base URL   {}/v1\n  \
             Web page   {}/\n  \
             Running    for {up} {place}, version {}, process {}\n  \
             Providers  {providers}\n  \
             Routes     {}\n  \
             Settings   {}{}",
            self.url,
            self.url,
            self.url,
            self.note.version,
            self.note.pid,
            self.status["routes"].as_u64().unwrap_or_default(),
            self.config.display(),
            at_sign_in_row(self.at_sign_in),
        );
        for notice in self.notices() {
            // Writing to a String does not fail.
            let _ = write!(text, "\n- {notice}");
        }
        text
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
            background: true,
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
            at_sign_in: AtSignIn::Off,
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
