//! `speakmux setup`: everything a first use needs, one question at a time.
//!
//! Each step looks at what is there and asks only for what is missing, so
//! the command can be run again and takes nothing away.

use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};
use speakmux_core::config::LOCAL_KIND;
use speakmux_providers::registry;
use speakmux_server::admin::SETUP_LINK;

use crate::background::{AtSignIn, Manager};
use crate::gateway::Gateway;
use crate::outcome::{run as run_command, say};
use crate::provider::{Imported, KeyFrom, New};
use crate::start::{checked, launch};
use crate::{ask, home, keys, local_models, provider, web};

/// The two routes that setup makes, with the side of each.
const ROUTES: [(&str, &str, &str); 2] = [
    ("stt", "default-stt", "Speech to text"),
    ("tts", "default-tts", "Text to speech"),
];

/// The voice alias that `default-tts` uses.
const VOICE: &str = "default";

/// What a script is told that names no provider.
const NO_PROVIDER: &str = "there is no provider yet: name one with `--provider`, and where its key \
                           comes from with `--key-env` or `--key-stdin`";

/// How many ports after the usual one are tried for a free one.
const PORTS: u16 = 20;

/// What `setup` was given.
pub struct Given {
    pub provider: Option<String>,
    pub key: KeyFrom,
    /// Whether its key is saved when nobody can say whether it works.
    pub untested: bool,
    pub app: Option<String>,
    pub autostart: bool,
    pub no_start: bool,
    pub yes: bool,
}

/// Sets up the gateway of the settings file `config`.
pub fn run(config: &Path, given: Given) -> ExitCode {
    run_command(async {
        if !given.yes && !ask::can_ask() {
            return Err(
                "there is no terminal to ask in: add `--yes` to take the suggested answers, and \
                 name a provider with `--provider` and `--key-env` or `--key-stdin`"
                    .to_owned(),
            );
        }
        if given.yes && given.provider.is_none() && !config.exists() {
            return Err(NO_PROVIDER.to_owned());
        }
        make_settings(config)?;
        providers(config, &given).await?;
        copy_keys(config, given.yes).await?;
        local_models::offer_missing(config, given.yes).await?;
        for (side, route, shown) in ROUTES {
            add_route(config, side, route, shown, given.yes).await?;
        }
        let secret = app_key(config, given.app, given.yes).await?;
        if !given.yes {
            password(config).await?;
        }
        if !given.no_start {
            start(config, given.yes).await?;
            at_sign_in(config, given.autostart, given.yes)?;
        }
        say(&last_words(config, secret.as_deref()).await?);
        Ok(ExitCode::SUCCESS)
    })
}

/// Makes the settings file when there is none, for a port that is free.
fn make_settings(config: &Path) -> Result<(), String> {
    if config.exists() {
        ask::show(&format!("Your settings are in {}\n", config.display()));
        return Ok(());
    }
    let port = free_port(home::PORT);
    home::make(config, port)?;
    ask::show(&format!("Your settings go in {}\n", config.display()));
    if port != home::PORT {
        ask::show(&format!(
            "Another program uses port {}, so speakmux gets port {port}.\n",
            home::PORT
        ));
    }
    Ok(())
}

/// The first port from `usual` on that no program uses; `usual` when there is
/// none near it, so that the start says what is wrong.
fn free_port(usual: u16) -> u16 {
    (usual..usual.saturating_add(PORTS))
        .find(|port| TcpListener::bind((Ipv4Addr::LOCALHOST, *port)).is_ok())
        .unwrap_or(usual)
}

/// Adds the provider that was given, asks for one when there is none, and
/// then for more.
async fn providers(config: &Path, given: &Given) -> Result<(), String> {
    let yes = given.yes;
    let services = Gateway::open(config).await?.get("/services").await?;
    let mut count = services.as_array().map_or(0, Vec::len);
    if given.provider.is_some() {
        let kind = given.provider.clone();
        add(config, kind, given.key.clone(), given.untested, &services).await?;
        count += 1;
    }
    if yes && count == 0 {
        return Err(NO_PROVIDER.to_owned());
    }
    while !yes && (count == 0 || ask::yes("Add another provider?", false, "`--yes`")?) {
        let services = Gateway::open(config).await?.get("/services").await?;
        // A wrong key is no reason to begin again.
        match add(config, None, KeyFrom::Asked, false, &services).await {
            Ok(()) => count += 1,
            Err(problem) => {
                ask::show(&format!("{problem}\n"));
                if count == 0 && !ask::yes("Try again?", true, "`--yes`")? {
                    return Err("speakmux needs a provider; `speakmux setup` goes on".to_owned());
                }
            }
        }
    }
    Ok(())
}

async fn add(
    config: &Path,
    kind: Option<String>,
    key: KeyFrom,
    untested: bool,
    services: &Value,
) -> Result<(), String> {
    let given = provider::Given {
        kind,
        name: None,
        base_url: None,
        stt_models: Vec::new(),
        tts_models: Vec::new(),
        key,
        untested,
        proxy: None,
    };
    let new: New = provider::asked(given, services)?;
    let gateway = Gateway::open(config).await?;
    let saved = provider::save(&gateway, config, &new).await?;
    ask::show(&format!("{saved}\n"));
    Ok(())
}

/// Offers to copy the keys that the settings take from environment
/// variables: the gateway could not run in the background with them.
async fn copy_keys(config: &Path, yes: bool) -> Result<(), String> {
    if let Imported::Copied(names) = provider::import(config, yes).await? {
        ask::show(&format!("Copied {names}.\n"));
    }
    Ok(())
}

/// Offers the route `route` for the side `side` when there is none of that
/// name and a provider serves that side.
async fn add_route(
    config: &Path,
    side: &str,
    route: &str,
    shown: &str,
    yes: bool,
) -> Result<(), String> {
    let targets = {
        let gateway = Gateway::open(config).await?;
        let routes = gateway.get("/routes").await?;
        if routes
            .as_array()
            .into_iter()
            .flatten()
            .any(|found| found["name"] == route)
        {
            return Ok(());
        }
        let ready = local_models::ready(&gateway).await?;
        targets(&gateway.get("/services").await?, side, &ready)
    };
    if targets.is_empty() {
        return Ok(());
    }
    let first = first_of_each(&targets);
    let chosen = if yes || targets.len() == 1 {
        first
    } else {
        ask::show(&format!(
            "\n{shown}: your app asks for `{route}`, and speakmux tries these in order.\n"
        ));
        choose(&targets, first)?
    };
    if chosen.is_empty() {
        return Ok(());
    }

    // The voices of some providers are a list that they are asked for.
    let gateway = if side == "tts" {
        Gateway::open_with_voices(config).await?
    } else {
        Gateway::open(config).await?
    };
    let mut changes =
        vec![json!({ "op": "add_route", "name": route, "side": side, "targets": chosen })];
    let mut spoken = String::new();
    if side == "tts" {
        let voices = voices(&gateway, &chosen).await;
        if let Some(first) = voices.first() {
            let voice = first["voice"].as_str().unwrap_or_default();
            spoken = format!(" It speaks with the voice `{voice}`.");
            changes.push(json!({ "op": "add_alias", "name": VOICE, "voices": voices }));
            changes.push(json!({ "op": "route_voice", "route": route, "voice": VOICE }));
        }
    }
    gateway.change(&changes).await?;
    ask::show(&format!(
        "Made the route `{route}`: {}.{spoken}\n",
        chosen.join(", then ")
    ));
    Ok(())
}

/// Every model that `services` serve on `side`, as `provider/model`. The
/// models of a provider are in the order its manifest gives them. Of the
/// models on this computer only those that are `ready` count.
fn targets(services: &Value, side: &str, ready: &[String]) -> Vec<String> {
    let mut targets = Vec::new();
    for service in services.as_array().into_iter().flatten() {
        let name = service["name"].as_str().unwrap_or_default();
        let known = registry::known_models(service["kind"].as_str().unwrap_or_default());
        let mut models: Vec<&str> = service["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|model| model["side"] == side)
            .filter_map(|model| model["id"].as_str())
            .filter(|model| service["kind"] != LOCAL_KIND || ready.iter().any(|name| name == model))
            .collect();
        models.sort_by_key(|model| {
            let place = known.iter().position(|(id, _)| id == model);
            place.unwrap_or(known.len())
        });
        targets.extend(models.iter().map(|model| format!("{name}/{model}")));
    }
    targets
}

/// The first target of each provider: a second provider answers when the
/// first cannot.
fn first_of_each(targets: &[String]) -> Vec<String> {
    let provider = |target: &str| target.split('/').next().map(str::to_owned);
    let mut chosen: Vec<String> = Vec::new();
    for target in targets {
        if chosen.last().and_then(|last| provider(last)) != provider(target) {
            chosen.push(target.clone());
        }
    }
    chosen
}

/// The targets that are chosen by their numbers, in that order. Pressing
/// Enter takes `usual`, and 0 none.
fn choose(targets: &[String], usual: Vec<String>) -> Result<Vec<String>, String> {
    let mut list = String::new();
    for (place, target) in targets.iter().enumerate() {
        list.push_str(&format!("  {:>2}  {target}\n", place + 1));
    }
    ask::show(&list);
    let numbers: Vec<String> = targets
        .iter()
        .enumerate()
        .filter(|(_, target)| usual.contains(target))
        .map(|(place, _)| (place + 1).to_string())
        .collect();
    let question = format!(
        "Numbers in order, such as 2 1, or 0 for no route [{}]:",
        numbers.join(" ")
    );
    loop {
        let answer = ask::line(&question, "`--yes`")?;
        match chosen(&answer, targets) {
            Some(chosen) if chosen.is_empty() && answer.is_empty() => return Ok(usual),
            Some(chosen) => return Ok(chosen),
            None => ask::show(&format!(
                "Please give numbers from 1 to {}, each once.\n",
                targets.len()
            )),
        }
    }
}

/// The targets whose numbers `answer` gives; none for 0 or nothing, and
/// `None` for anything else.
fn chosen(answer: &str, targets: &[String]) -> Option<Vec<String>> {
    if answer == "0" {
        return Some(Vec::new());
    }
    let mut chosen = Vec::new();
    let words = answer.split([' ', ',']).filter(|word| !word.is_empty());
    for word in words {
        let place = word.parse::<usize>().ok()?.checked_sub(1)?;
        let target = targets.get(place)?.clone();
        if chosen.contains(&target) {
            return None;
        }
        chosen.push(target);
    }
    Some(chosen)
}

/// The first voice of each of `targets` that has one, as the voices of an
/// alias. A server of the user's own may list none.
async fn voices(gateway: &Gateway, targets: &[String]) -> Vec<Value> {
    let mut voices = Vec::new();
    for target in targets {
        let path = format!("/playground/voices?model={target}");
        let listed = gateway.get(&path).await.unwrap_or_default();
        if let Some(voice) = listed["data"][0]["id"].as_str() {
            voices.push(json!({ "target": target, "voice": voice }));
        }
    }
    voices
}

/// Makes the key of an app: the one that was given, or while there is none
/// the one that is asked for.
async fn app_key(config: &Path, app: Option<String>, yes: bool) -> Result<Option<String>, String> {
    let name = match app {
        Some(name) => name,
        None if yes => return Ok(None),
        None => {
            let keys = Gateway::open(config).await?.get("/access-keys").await?;
            let none = ["keys", "file_keys"]
                .iter()
                .all(|list| keys[*list].as_array().is_none_or(Vec::is_empty));
            if !none || keys["required"] == false {
                return Ok(None);
            }
            let name = ask::line(
                "\nThe name of your app, for a key of its own (Enter to do it later):",
                "`--app`",
            )?;
            if name.is_empty() {
                return Ok(None);
            }
            name
        }
    };
    let gateway = Gateway::open(config).await?;
    keys::make(&gateway, &name).await.map(Some)
}

/// Offers to choose the password of the web page while there is none.
async fn password(config: &Path) -> Result<(), String> {
    let session = Gateway::open(config).await?.get("/session").await?;
    if session["set_up"] == true {
        return Ok(());
    }
    loop {
        let password = ask::hidden(
            "Choose a password for the web page, not shown (Enter to do it later):",
            "`--yes`",
        )?;
        if password.is_empty() {
            return Ok(());
        }
        if ask::hidden("The same again:", "`--yes`")? != password {
            ask::show("They differ.\n");
            continue;
        }
        let gateway = Gateway::open(config).await?;
        let link = gateway.post(SETUP_LINK, None).await?;
        let link = link["link"].as_str().unwrap_or_default();
        let code = link.split_once("#code=").map_or("", |(_, code)| code);
        let body = json!({ "code": code, "password": password });
        match gateway.post("/setup", Some(&body)).await {
            Ok(_) => return Ok(()),
            Err(problem) => ask::show(&format!("{problem}\n")),
        }
    }
}

/// Offers to start the gateway in the background when it does not run.
async fn start(config: &Path, yes: bool) -> Result<(), String> {
    if Gateway::open(config).await?.runs() {
        return Ok(());
    }
    if !yes && !ask::yes("\nStart speakmux now?", true, "`--yes`")? {
        return Ok(());
    }
    launch(config, &checked(config)?).await.map(drop)
}

/// Offers to start the gateway at each sign-in, where that can be done.
fn at_sign_in(config: &Path, asked_for: bool, yes: bool) -> Result<(), String> {
    let ready = checked(config)?;
    let manager = Manager::found();
    let offered = manager.at_sign_in(ready.service()) == AtSignIn::Off;
    let question = "Start it each time you sign in to this computer?";
    if asked_for || (!yes && offered && ask::yes(question, false, "`--autostart`")?) {
        manager.set_at_sign_in(ready.service(), true, ready.grace())?;
    }
    Ok(())
}

/// What an app needs, and what is left to do.
async fn last_words(config: &Path, secret: Option<&str>) -> Result<String, String> {
    let gateway = Gateway::open(config).await?;
    let url = gateway.url().to_owned();
    let runs = gateway.runs();
    let routes = gateway.get("/routes").await?;
    let names: Vec<&str> = routes
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|route| route["name"].as_str())
        .collect();
    let state = if runs {
        format!("speakmux is running at {url}")
    } else {
        "speakmux is set up. `speakmux start` starts it.".to_owned()
    };
    let mut text = format!("\n{state}\n  Base URL   {url}/v1");
    if !names.is_empty() {
        text.push_str(&format!("\n  Models     {}", names.join(", ")));
    }
    if let Some(secret) = secret {
        text.push_str(&format!("\n  API key    {secret}  (shown only now)"));
    } else {
        text.push_str("\n  API key    `speakmux key create my-app` makes one");
    }
    let speaks = routes
        .as_array()
        .into_iter()
        .flatten()
        .any(|route| route["name"] == "default-tts" && route["default_voice"] == VOICE);
    if let Some(sample) = sample(&url, &names, speaks) {
        text.push_str(&format!("\n\nWith OpenAI's Python package:\n\n{sample}"));
    }
    if runs {
        if let Some(link) = web::setup_link(&gateway).await? {
            text.push_str(&format!("\n\n{}", link.trim_end()));
        } else {
            text.push_str("\n\n`speakmux web` opens the web page.");
        }
    }
    Ok(text)
}

/// A few lines of Python for the routes that setup made. `speaks` says
/// whether `default-tts` has a voice of its own.
fn sample(url: &str, routes: &[&str], speaks: bool) -> Option<String> {
    let mut lines = vec![
        "from openai import OpenAI".to_owned(),
        format!("client = OpenAI(base_url=\"{url}/v1\", api_key=\"YOUR_KEY\")"),
    ];
    let start = lines.len();
    let voice = if speaks { VOICE } else { "YOUR_VOICE" };
    if routes.contains(&"default-tts") {
        lines.push(format!(
            "client.audio.speech.create(model=\"default-tts\", voice=\"{voice}\", \
             input=\"Hello\").write_to_file(\"hello.wav\")"
        ));
    }
    if routes.contains(&"default-stt") {
        lines.push(
            "print(client.audio.transcriptions.create(model=\"default-stt\", \
             file=open(\"hello.wav\", \"rb\")).text)"
                .to_owned(),
        );
    }
    (lines.len() > start).then(|| format!("    {}", lines.join("\n    ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_route_begins_with_the_first_model_of_each_provider() {
        let services = json!([
            { "name": "deepgram", "kind": "deepgram", "models": [
                { "id": "aura-2", "side": "tts" }, { "id": "nova-3", "side": "stt" },
            ] },
            { "name": "mine", "kind": "groq", "models": [
                { "id": "zq-new", "side": "stt" },
                { "id": "whisper-large-v3-turbo", "side": "stt" },
                { "id": "whisper-large-v3", "side": "stt" },
            ] },
        ]);
        let stt = targets(&services, "stt", &[]);
        assert_eq!(
            stt,
            [
                "deepgram/nova-3",
                "mine/whisper-large-v3",
                "mine/whisper-large-v3-turbo",
                "mine/zq-new"
            ]
        );
        assert_eq!(
            first_of_each(&stt),
            ["deepgram/nova-3", "mine/whisper-large-v3"]
        );
        assert_eq!(targets(&services, "tts", &[]), ["deepgram/aura-2"]);
    }

    #[test]
    fn a_model_of_this_computer_is_in_a_route_once_it_is_here() {
        let services = json!([
            { "name": "here", "kind": "local", "models": [
                { "id": "whisper-turbo", "side": "stt" }, { "id": "omnilingual-1b", "side": "stt" },
                { "id": "supertonic-3", "side": "tts" },
            ] },
        ]);
        assert!(targets(&services, "stt", &[]).is_empty());
        let ready = names(&["omnilingual-1b"]);
        assert_eq!(targets(&services, "stt", &ready), ["here/omnilingual-1b"]);
        assert!(targets(&services, "tts", &ready).is_empty());
    }

    #[test]
    fn a_port_that_is_taken_is_passed_over() {
        let Ok(taken) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else {
            return;
        };
        let port = taken.local_addr().map_or(0, |address| address.port());
        assert_ne!(free_port(port), port);
    }

    #[test]
    fn numbers_choose_targets_in_their_order() {
        let targets = names(&["a/1", "a/2", "b/1"]);
        assert_eq!(chosen("3 1", &targets), Some(names(&["b/1", "a/1"])));
        assert_eq!(chosen("3,1", &targets), Some(names(&["b/1", "a/1"])));
        assert_eq!(chosen("0", &targets), Some(Vec::new()));
        assert_eq!(chosen("", &targets), Some(Vec::new()));
        for wrong in ["4", "1 1", "x", "0 1", "-1"] {
            assert_eq!(chosen(wrong, &targets), None, "{wrong}");
        }
    }

    #[test]
    fn the_sample_names_only_routes_that_exist() {
        let url = "http://127.0.0.1:8080";
        assert_eq!(sample(url, &["mine"], true), None);
        let one = sample(url, &["default-stt"], true).unwrap_or_default();
        assert!(
            one.contains("transcriptions") && !one.contains("speech.create"),
            "{one}"
        );
    }
}
