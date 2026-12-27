//! `speakmux model`: the speech models on this computer, listed, downloaded
//! and removed.

use std::io::{self, IsTerminal as _};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use speakmux_core::config::LOCAL_KIND;
use speakmux_local::downloads::megabytes;
use speakmux_server::admin::LocalModels;

use crate::ask;
use crate::gateway::Gateway;
use crate::outcome::{lasted, pretty, run as run_command, say};

/// Where the admin API has them.
const MODELS: &str = "/local-models";

/// How often a download is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// What a model needs in a build that has no speech library.
const NOT_BUILT_IN: &str = "This speakmux was built without speech on this computer, so it can use \
                            none of them.";

/// The models a gateway offers for this computer, run by this program in
/// processes of its own.
pub fn offered() -> LocalModels {
    let models = LocalModels::default();
    #[cfg(feature = "local-speech")]
    if let Ok(path) = std::env::current_exe() {
        return models.run_by(speakmux_local::host::Program {
            path,
            args: vec!["local-worker".into()],
        });
    }
    models
}

/// Runs a model for the gateway that started this process, until the gateway
/// closes the input.
#[cfg(feature = "local-speech")]
pub fn work() -> ExitCode {
    match speakmux_local::worker::run(io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        // The gateway has gone in the middle of a message.
        Err(_) => ExitCode::FAILURE,
    }
}

/// Lists the models for this computer and which are here.
pub fn list(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let list = Gateway::open(config).await?.get(MODELS).await?;
        say(&if as_json {
            pretty(&list)
        } else {
            list_text(&list)
        });
        Ok(ExitCode::SUCCESS)
    })
}

fn list_text(list: &Value) -> String {
    let mut text = format!(
        "Models for this computer, in {}{}",
        word(list, "folder"),
        free(list)
    );
    for (side, shown) in [("stt", "Speech to text"), ("tts", "Text to speech")] {
        text.push_str(&format!("\n\n{shown}"));
        for model in models(list).filter(|model| model["side"] == side) {
            text.push_str(&format!(
                "\n  {:<16}  {}\n      {}",
                word(model, "name"),
                standing(model),
                word(model, "about")
            ));
        }
    }
    if list["built_in"] != true {
        text.push_str("\n\n");
        text.push_str(NOT_BUILT_IN);
    }
    text
}

/// Where `model` stands, in words.
fn standing(model: &Value) -> String {
    let received = bytes(model, "received_bytes");
    let download = megabytes(bytes(model, "download_bytes"));
    match word(model, "state") {
        "ready" => format!("ready, {}", megabytes(bytes(model, "disk_bytes"))),
        "waiting" => "waits for another download".to_owned(),
        "downloading" => format!("downloading, {} of {download}", megabytes(received)),
        "unpacking" => "is being unpacked".to_owned(),
        "broken" => format!(
            "a file is missing or was changed: `speakmux model get {}` puts it right",
            word(model, "name")
        ),
        "failed" => format!("the download failed: {}", word(model, "problem")),
        _ if received > 0 => format!("not here yet: {} of {download} came", megabytes(received)),
        _ => format!("not here, a download of {download}"),
    }
}

/// Downloads the model `name`, or one that is chosen, after a question about
/// its licence unless `sure`, and waits until it can be used.
pub fn get(config: &Path, name: Option<String>, sure: bool) -> ExitCode {
    run_command(fetch(config, name, None, sure))
}

/// What [`get`] does. Without a `name`, one of the models of `side` is chosen,
/// or one of all.
async fn fetch(
    config: &Path,
    name: Option<String>,
    side: Option<&str>,
    sure: bool,
) -> Result<ExitCode, String> {
    // Not held while the questions wait.
    let list = Gateway::open(config).await?.get(MODELS).await?;
    if list["built_in"] != true {
        return Err(format!(
            "{NOT_BUILT_IN} From a copy of the repository, `cargo xtask local-engine` and then \
                 `cargo build --release --features local-speech` makes one that can."
        ));
    }
    let name = match name {
        Some(name) => name,
        None => chosen(&list, side)?,
    };
    let model = named(&list, &name)?;
    if model["state"] == "ready" {
        say(&format!("{name} is here already."));
        return Ok(ExitCode::SUCCESS);
    }
    let license = word(&model["license"], "name").to_owned();
    if sure {
        say(&format!(
            "You agree to its licence with `--yes`: {license}."
        ));
    } else {
        ask::show(&offer(&list, model));
        let question = format!("Do you agree to the {license} licence, and download it?");
        if !ask::yes(&question, false, "`--yes`, which agrees to the licence")? {
            say("Nothing was downloaded.");
            return Ok(ExitCode::SUCCESS);
        }
    }
    let gateway = Gateway::open(config).await?;
    let path = format!("{MODELS}/{name}/download");
    gateway
        .post(&path, Some(&json!({ "license": license })))
        .await?;
    ask::show(if gateway.runs() {
        "The gateway downloads it, also when you press Ctrl+C here.\n"
    } else {
        "Ctrl+C stops it, and the same command goes on from there. The gateway can be started \
             when it is done.\n"
    });
    wait(&gateway, &name).await
}

/// Offers to download a model for each side that has none here, when a provider
/// of the settings runs on this computer; a script is told the command, because
/// its owner has to agree to the licence.
///
/// # Errors
///
/// One sentence that says why the gateway could not be asked, or a question
/// not be read. A download that fails is said and is no error.
pub async fn offer_missing(config: &Path, yes: bool) -> Result<(), String> {
    for (side, shown) in [("stt", "speech to text"), ("tts", "text to speech")] {
        let gateway = Gateway::open(config).await?;
        if !has_local(&gateway.get("/services").await?) {
            return Ok(());
        }
        let list = gateway.get(MODELS).await?;
        drop(gateway);
        let mut models = models(&list).filter(|model| model["side"] == side);
        if list["built_in"] != true || models.any(|model| model["state"] == "ready") {
            continue;
        }
        if yes {
            ask::show(&format!(
                "There is no model for {shown} on this computer yet: `speakmux model get` \
                 downloads one, and `speakmux setup` then makes a route for it.\n"
            ));
            continue;
        }
        let question = format!("\nDownload a model for {shown} on this computer now?");
        if !ask::yes(&question, true, "`--yes`")? {
            continue;
        }
        if let Err(problem) = fetch(config, None, Some(side), false).await {
            ask::show(&format!("{problem}\n"));
        }
    }
    Ok(())
}

/// The models that are on this computer, by name.
///
/// # Errors
///
/// One sentence that says why the gateway could not be asked.
pub async fn ready(gateway: &Gateway) -> Result<Vec<String>, String> {
    let list = gateway.get(MODELS).await?;
    let ready = models(&list).filter(|model| model["state"] == "ready");
    Ok(ready.map(|model| word(model, "name").to_owned()).collect())
}

/// Whether one of `services` runs on this computer.
fn has_local(services: &Value) -> bool {
    let mut services = services.as_array().into_iter().flatten();
    services.any(|service| service["kind"] == LOCAL_KIND)
}

/// The name of a model that is not here, chosen from those of `list` that
/// serve `side`, or from all.
fn chosen(list: &Value, side: Option<&str>) -> Result<String, String> {
    let missing: Vec<&Value> = models(list)
        .filter(|model| model["state"] != "ready")
        .filter(|model| side.is_none_or(|side| model["side"] == side))
        .collect();
    if missing.is_empty() {
        return Err("every model is here already".to_owned());
    }
    let choices: Vec<String> = missing
        .iter()
        .map(|model| {
            format!(
                "{:<16}  {:>7}  {}",
                word(model, "name"),
                megabytes(bytes(model, "download_bytes")),
                word(model, "about")
            )
        })
        .collect();
    let place = ask::choose(
        "Which model do you want to download?",
        &choices,
        "the model, such as `speakmux model get whisper-turbo`",
    )?;
    Ok(word(missing[place], "name").to_owned())
}

/// What its owner should know before the yes.
fn offer(list: &Value, model: &Value) -> String {
    let license = &model["license"];
    let (download, disk) = (bytes(model, "download_bytes"), bytes(model, "disk_bytes"));
    let mut text = format!(
        "{}\n  {}\n\n  Download  {}, and {} on the disk once it is unpacked\n  Folder    {}{}\n",
        word(model, "title"),
        word(model, "about"),
        megabytes(download),
        megabytes(disk),
        word(list, "folder"),
        free(list),
    );
    if let Some(memory) = model["memory_bytes"].as_u64() {
        text.push_str(&format!(
            "  Memory    about {} while it is used\n",
            megabytes(memory)
        ));
    }
    text.push_str(&format!(
        "  Licence   {}. {}\n            {}\n\n",
        word(license, "name"),
        word(license, "about"),
        word(license, "url")
    ));
    text
}

/// Waits until the download of `name` is over, and shows how far it is.
async fn wait(gateway: &Gateway, name: &str) -> Result<ExitCode, String> {
    let mut shown = Shown::default();
    loop {
        let list = gateway.get(MODELS).await?;
        let model = named(&list, name)?;
        match word(model, "state") {
            "ready" => {
                shown.end();
                say(&format!("{name} is ready."));
                return Ok(ExitCode::SUCCESS);
            }
            "waiting" | "downloading" | "unpacking" => shown.show(model),
            "failed" => {
                shown.end();
                return Err(format!(
                    "{name} was not downloaded: {}. `speakmux model get {name}` tries again.",
                    word(model, "problem")
                ));
            }
            _ => {
                shown.end();
                return Err(format!("the download of {name} was stopped"));
            }
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// What the terminal shows of a download: one line that changes, or, in a
/// file, a line for every tenth.
#[derive(Default)]
struct Shown {
    /// The characters of the line that is shown now.
    width: usize,
    last: String,
    /// When bytes first came, and how many there were.
    began: Option<(Instant, u64)>,
}

impl Shown {
    fn show(&mut self, model: &Value) {
        let live = io::stderr().is_terminal();
        let received = bytes(model, "received_bytes");
        let whole = bytes(model, "download_bytes").max(1);
        let line = match word(model, "state") {
            "waiting" => "waits for another download".to_owned(),
            "unpacking" => "unpacking, which takes a minute or two".to_owned(),
            _ if live => {
                let (since, first) = *self.began.get_or_insert((Instant::now(), received));
                format!(
                    "{:>3} %  {} of {}{}",
                    received * 100 / whole,
                    megabytes(received),
                    megabytes(whole),
                    left(
                        since.elapsed(),
                        received - first.min(received),
                        whole - received.min(whole)
                    ),
                )
            }
            _ => format!("{} %", received * 10 / whole * 10),
        };
        if line == self.last {
            return;
        }
        if live {
            ask::show(&format!("\r{line:<width$}", width = self.width));
            self.width = line.chars().count();
        } else {
            ask::show(&format!("{line}\n"));
        }
        self.last = line;
    }

    /// Ends the line that changes.
    fn end(&mut self) {
        if self.width > 0 {
            ask::show("\n");
            self.width = 0;
        }
    }
}

/// How long the rest of a download takes when it goes on as it did for
/// `spent`, once that can be said.
fn left(spent: Duration, came: u64, rest: u64) -> String {
    if spent < Duration::from_secs(3) || came == 0 {
        return String::new();
    }
    let seconds = spent.as_secs_f64() * rest as f64 / came as f64;
    format!(", {} left", lasted(seconds.ceil() as u64))
}

/// Removes the model `name` from this computer, after a question unless
/// `sure`. What an unfinished download left goes too.
pub fn remove(config: &Path, name: &str, sure: bool) -> ExitCode {
    run_command(async {
        let list = Gateway::open(config).await?.get(MODELS).await?;
        let model = named(&list, name)?;
        if model["state"] == "absent" && bytes(model, "received_bytes") == 0 {
            say(&format!("{name} is not on this computer."));
            return Ok(ExitCode::SUCCESS);
        }
        let question = format!("Remove {name} from this computer?");
        if !sure && !ask::yes(&question, false, "`--yes`")? {
            say("Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
        let gateway = Gateway::open(config).await?;
        gateway.delete(&format!("{MODELS}/{name}")).await?;
        say(&format!("{name} is removed from this computer."));
        Ok(ExitCode::SUCCESS)
    })
}

/// The model `name` of `list`.
fn named<'a>(list: &'a Value, name: &str) -> Result<&'a Value, String> {
    let found = models(list).find(|model| model["name"] == name);
    found.ok_or_else(|| {
        let names: Vec<&str> = models(list).map(|model| word(model, "name")).collect();
        format!(
            "speakmux offers no model `{}` for this computer; there are {}",
            name.escape_debug(),
            names.join(", ")
        )
    })
}

fn models(list: &Value) -> impl Iterator<Item = &Value> {
    list["models"].as_array().into_iter().flatten()
}

/// The room left on the disk of the models, in words.
fn free(list: &Value) -> String {
    let free = list["free_bytes"].as_u64();
    free.map_or_else(String::new, |free| format!(" ({} free)", megabytes(free)))
}

fn word<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn bytes(value: &Value, key: &str) -> u64 {
    value[key].as_u64().unwrap_or_default()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn model(state: &str, received: u64) -> Value {
        json!({
            "name": "small", "title": "A small model", "side": "stt", "about": "For tests.",
            "license": { "name": "MIT", "url": "https://example.com/", "about": "Anything goes." },
            "download_bytes": 5_000_000, "disk_bytes": 9_000_000, "memory_bytes": null,
            "state": state, "received_bytes": received, "problem": "the disk is full",
        })
    }

    #[test]
    fn the_list_says_where_each_model_stands() {
        for (state, received, said) in [
            ("absent", 0, "not here, a download of 5 MB"),
            ("absent", 1_500_000, "not here yet: 2 MB of 5 MB came"),
            ("waiting", 0, "waits for another download"),
            ("downloading", 2_000_000, "downloading, 2 MB of 5 MB"),
            ("unpacking", 5_000_000, "is being unpacked"),
            ("ready", 0, "ready, 9 MB"),
            (
                "broken",
                0,
                "a file is missing or was changed: `speakmux model get small` puts it right",
            ),
            ("failed", 0, "the download failed: the disk is full"),
        ] {
            let list = json!({
                "built_in": true, "folder": "/m", "free_bytes": 77_000_000,
                "models": [model(state, received)],
            });
            assert_eq!(
                list_text(&list),
                format!(
                    "Models for this computer, in /m (77 MB free)\n\nSpeech to text\n  \
                     small             {said}\n      For tests.\n\nText to speech"
                )
            );
        }
    }

    #[test]
    fn the_offer_names_the_size_the_place_and_the_licence() {
        let list = json!({ "folder": "/m", "free_bytes": null });
        assert_eq!(
            offer(&list, &model("absent", 0)),
            "A small model\n  For tests.\n\n  Download  5 MB, and 9 MB on the disk once it is \
             unpacked\n  Folder    /m\n  Licence   MIT. Anything goes.\n            \
             https://example.com/\n\n"
        );
    }

    #[test]
    fn the_time_left_is_said_once_it_is_known() {
        assert_eq!(left(Duration::from_secs(1), 10, 90), "");
        assert_eq!(left(Duration::from_secs(10), 0, 90), "");
        assert_eq!(left(Duration::from_secs(10), 10, 90), ", 1 min left");
        assert_eq!(left(Duration::from_secs(10), 50, 50), ", 10 s left");
    }
}
