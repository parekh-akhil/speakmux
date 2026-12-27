//! `speakmux provider`: the speech providers of the gateway and their keys.
//!
//! The settings file calls a provider entry by its name, such as `groq`; the
//! web page and the admin API call it a service.

use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};
use speakmux_core::config::{ConfigFiles, LOCAL_KIND, SecretsFile, is_entry_name, load};
use speakmux_providers::registry;

use crate::check_config::read;
use crate::gateway::Gateway;
use crate::outcome::{ago, pretty, run as run_command, say};
use crate::{ask, home};

/// What a server that needs no key is given: an entry needs one, and such a
/// server ignores it.
const NO_KEY: &str = "not-needed";

/// Where a key comes from. Never an argument: other users of a computer can
/// read what a program is started with, and a shell keeps it.
#[derive(Clone)]
pub enum KeyFrom {
    /// Typed, and not shown.
    Asked,
    /// The first line of standard input.
    Piped,
    /// An environment variable of this terminal.
    Variable(String),
}

/// What `provider add` was given.
pub struct Given {
    pub kind: Option<String>,
    pub name: Option<String>,
    pub base_url: Option<String>,
    pub stt_models: Vec<String>,
    pub tts_models: Vec<String>,
    pub key: KeyFrom,
    /// Whether a key is saved when nobody can say whether it works.
    pub untested: bool,
    /// The proxy its calls go through, or `direct`.
    pub proxy: Option<String>,
}

/// A provider to add, or a key for one that is there.
pub struct New {
    pub kind: String,
    pub name: String,
    pub base_url: Option<String>,
    pub stt_models: Vec<String>,
    pub tts_models: Vec<String>,
    /// Its key; `None` for the models on this computer.
    pub value: Option<String>,
    pub untested: bool,
    /// The proxy of the provider, or, for another key of one that is there,
    /// of the key.
    pub proxy: Option<String>,
}

/// Adds a provider to the settings file `config`, which is made when there
/// is none. For a provider that is there, the key is added to its others.
pub fn add(config: &Path, given: Given) -> ExitCode {
    run_command(async {
        // Not held while the questions wait.
        let there = if config.exists() {
            Gateway::open(config).await?.get("/services").await?
        } else {
            Value::Null
        };
        let new = asked(given, &there)?;
        home::make(config, home::PORT)?;
        let gateway = Gateway::open(config).await?;
        let mut text = save(&gateway, config, &new).await?;
        if !gateway.runs() {
            text.push_str("\n`speakmux start` starts the gateway.");
        }
        say(&text);
        Ok(ExitCode::SUCCESS)
    })
}

/// `given`, with everything that is missing asked for. Another key for one of
/// the `services` that are there needs neither an address nor models.
pub fn asked(given: Given, services: &Value) -> Result<New, String> {
    let kind = match given.kind {
        Some(kind) => known(kind)?,
        None => kinds()[ask::choose(
            "Which provider do you want to add?",
            &kinds()
                .iter()
                .map(|kind| described(kind))
                .collect::<Vec<_>>(),
            "the provider, such as `speakmux provider add groq`",
        )?]
        .to_owned(),
    };
    let needs_base_url = registry::needs_base_url(&kind) == Some(true);
    if given.base_url.is_some() && !needs_base_url {
        return Err(format!(
            "`{kind}` has one address, so it takes no `--base-url`"
        ));
    }
    let name = match given.name {
        Some(name) => name,
        None if needs_base_url && ask::can_ask() => {
            let name = ask::line("A short name for it [server]:", "`--name`")?;
            if name.is_empty() {
                "server".to_owned()
            } else {
                name
            }
        }
        None => kind.clone(),
    };
    if !is_entry_name(&name) {
        return Err(format!(
            "`{}` cannot be the name of a provider: use letters, digits, `_` and `-`",
            name.escape_debug()
        ));
    }
    let there = entry(services, &name).filter(|there| there["kind"] == kind.as_str());
    let base_url = match (given.base_url, there) {
        (None, Some(there)) => there["base_url"].as_str().map(str::to_owned),
        (None, None) if needs_base_url => Some(ask::line(
            "Its base URL, such as http://127.0.0.1:8000/v1:",
            "`--base-url`",
        )?),
        (given, _) => given,
    };
    let (mut stt_models, mut tts_models) = (given.stt_models, given.tts_models);
    let none = stt_models.is_empty() && tts_models.is_empty();
    if there.is_none() && none && registry::known_models(&kind).is_empty() {
        let flags = "`--stt-model` or `--tts-model`";
        stt_models = names(&ask::line(
            "Its speech to text models, with commas between them (Enter for none):",
            flags,
        )?);
        tts_models = names(&ask::line(
            "Its text to speech models (Enter for none):",
            flags,
        )?);
    }
    let value = if registry::needs_key(&kind) == Some(false) {
        if !matches!(given.key, KeyFrom::Asked) {
            return Err(format!(
                "`{kind}` runs on this computer, so it takes no key"
            ));
        }
        if given.proxy.is_some() {
            return Err(format!(
                "`{kind}` runs on this computer, so no proxy is used"
            ));
        }
        None
    } else {
        Some(key(&given.key, &shown_name(&kind), needs_base_url)?)
    };
    Ok(New {
        kind,
        name,
        base_url,
        stt_models,
        tts_models,
        value,
        untested: given.untested,
        proxy: given.proxy,
    })
}

/// The kinds of provider, the ones with an address of the user's own last.
/// The models on this computer are one when this speakmux can run them.
fn kinds() -> Vec<&'static str> {
    let mut kinds = registry::kinds().to_vec();
    kinds.retain(|kind| *kind != LOCAL_KIND || speakmux_local::library().is_some());
    kinds.sort_by_key(|kind| registry::needs_base_url(kind));
    kinds
}

/// `kind`, when the gateway has it.
fn known(kind: String) -> Result<String, String> {
    if kinds().contains(&kind.as_str()) {
        return Ok(kind);
    }
    if kind == LOCAL_KIND {
        return Err("this speakmux was built without speech on this computer".to_owned());
    }
    Err(format!(
        "there is no provider `{}`. speakmux has {}",
        kind.escape_debug(),
        kinds().join(", ")
    ))
}

/// The name of `kind` that its maker uses.
pub fn shown_name(kind: &str) -> String {
    registry::manifest(kind).map_or_else(|| kind.to_owned(), |manifest| manifest.name.clone())
}

fn described(kind: &str) -> String {
    let sides = match registry::sides(kind) {
        Some(sides) if sides.stt && sides.tts => "speech to text, text to speech",
        Some(sides) if sides.stt => "speech to text",
        Some(_) => "text to speech",
        None => "",
    };
    let name = if registry::needs_base_url(kind) == Some(true) {
        "Your own server".to_owned()
    } else {
        shown_name(kind)
    };
    let more = if registry::needs_base_url(kind) == Some(true) {
        " in OpenAI's format"
    } else {
        ""
    };
    format!("{name:<16} {sides}{more}")
}

/// The names in `text`, which has commas between them.
fn names(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The key of a provider shown as `provider`; one that is `optional` may be
/// left out.
fn key(from: &KeyFrom, provider: &str, optional: bool) -> Result<String, String> {
    const FLAGS: &str = "`--key-stdin` or `--key-env NAME`";
    let value = match from {
        KeyFrom::Piped => return ask::piped(),
        KeyFrom::Variable(name) => variable(name)?,
        KeyFrom::Asked if optional => {
            ask::hidden("Its API key, not shown (Enter if it needs none):", FLAGS)?
        }
        KeyFrom::Asked => ask::hidden(&format!("{provider} API key, not shown:"), FLAGS)?,
    };
    match (value.is_empty(), optional) {
        (false, _) => Ok(value),
        (true, true) => Ok(NO_KEY.to_owned()),
        (true, false) => Err("the key is empty, so nothing was saved".to_owned()),
    }
}

/// The value of the variable `name` of this terminal.
pub fn variable(name: &str) -> Result<String, String> {
    std::env::var(name)
        .map(|value| value.trim().to_owned())
        .map_err(|_| format!("the environment variable `{name}` is not set in this terminal"))
}

/// Tests the key of `new`, saves it with its provider in the settings file
/// `config` of `gateway`, and says what came of it.
///
/// # Errors
///
/// The one problem: the provider rejected the key, for example. Nothing is
/// saved then.
pub async fn save(gateway: &Gateway, config: &Path, new: &New) -> Result<String, String> {
    let services = gateway.get("/services").await?;
    let there = entry(&services, &new.name);
    if let Some(there) = there {
        may_have_another_key(there, new)?;
    }
    let Some(value) = &new.value else {
        return save_without_key(gateway, new, there.is_some()).await;
    };
    let secrets = ConfigFiles::at(config)
        .secrets()
        .map_err(|error| error.to_string())?;
    if there.is_some_and(|there| has_key(there, &secrets, value)) {
        return Err(format!("`{}` has this key already", new.name));
    }
    let provider = shown_name(&new.kind);
    let secret = json!({ "new_secret": {
        "name": free_name(&new.name, "_API_KEY", &secrets, value),
        "value": value,
    }});

    ask::show("Testing the key, which costs nothing...\n");
    let own = there.and_then(|there| there["proxy"].as_str());
    let to_test = json!({
        "kind": new.kind,
        "base_url": new.base_url,
        "key": secret,
        "proxy": new.proxy.as_deref().or(own),
    });
    let tested = gateway.post("/keys/test", Some(&to_test)).await?;
    let message = tested["message"].as_str().unwrap_or_default();
    let works = tested["result"] == "works";
    match tested["result"].as_str() {
        Some("works" | "not_offered") => {}
        Some("rejected") => {
            return Err(format!(
                "{provider} did not accept the key, so nothing was saved: {message}"
            ));
        }
        _ if new.untested => {}
        _ => {
            let problem = format!("it could not be found out whether the key works: {message}");
            if !ask::can_ask() {
                return Err(format!(
                    "{problem}\nAdd `--untested` to save it all the same."
                ));
            }
            ask::show(&format!("{problem}\n"));
            if !ask::yes("Save it all the same?", false, "`--untested`")? {
                return Err("nothing was saved".to_owned());
            }
        }
    }

    let mut changes = vec![if there.is_some() {
        json!({ "op": "add_key", "service": new.name, "key": secret })
    } else {
        json!({
            "op": "add_service",
            "name": new.name,
            "kind": new.kind,
            "base_url": new.base_url,
            "key": secret,
        })
    }];
    changes.extend(chosen_models(new));
    let reference = format!(
        "secret:{}",
        secret["new_secret"]["name"].as_str().unwrap_or("")
    );
    if let Some(proxy) = &new.proxy {
        changes.push(if there.is_some() {
            json!({ "op": "key_proxy", "service": new.name, "key": reference, "proxy": proxy })
        } else {
            json!({ "op": "service_proxy", "service": new.name, "proxy": proxy })
        });
    }
    gateway.change(&changes).await?;

    if works {
        // This test is kept, with the models that the key may use, so the
        // web page and `provider list` show it.
        let saved = json!({ "service": new.name, "key": reference });
        gateway.post("/keys/test", Some(&saved)).await?;
    }
    let services = gateway.get("/services").await?;
    let models = entry(&services, &new.name).map_or_else(String::new, models_of);
    let found = match tested["result"].as_str() {
        Some("works") => "The key works.",
        Some("not_offered") => "It has no free test, so the key was not tested.",
        _ => "The key was not tested.",
    };
    Ok(if there.is_some() {
        format!("{found} It is saved as another key of `{}`.", new.name)
    } else {
        format!("{found} {provider} is added as `{}`.{models}", new.name)
    })
}

/// Saves `new`, whose models run on this computer: there is no key to test.
async fn save_without_key(gateway: &Gateway, new: &New, there: bool) -> Result<String, String> {
    if there {
        return Err(format!("`{}` is there already", new.name));
    }
    let mut changes = vec![json!({
        "op": "add_service",
        "name": new.name,
        "kind": new.kind,
    })];
    changes.extend(chosen_models(new));
    gateway.change(&changes).await?;
    let services = gateway.get("/services").await?;
    let models = entry(&services, &new.name).map_or_else(String::new, models_of);
    Ok(format!(
        "{} is added as `{}`. It needs no key.{models}\n`speakmux model get` downloads a model, \
         and `speakmux setup` then makes a route for it.",
        shown_name(&new.kind),
        new.name
    ))
}

/// The changes that choose the models `new` names.
fn chosen_models(new: &New) -> impl Iterator<Item = Value> {
    [("stt", &new.stt_models), ("tts", &new.tts_models)]
        .into_iter()
        .filter(|(_, models)| !models.is_empty())
        .map(|(side, models)| {
            json!({
                "op": "service_models",
                "service": new.name,
                "side": side,
                "models": models,
            })
        })
}

/// That the provider `there` may get the key of `new`: they are the same
/// provider at the same address.
fn may_have_another_key(there: &Value, new: &New) -> Result<(), String> {
    let address = |url: &str| url.trim_end_matches('/').to_owned();
    let same = there["kind"] == new.kind.as_str()
        && there["base_url"].as_str().map(address) == new.base_url.as_deref().map(address);
    if same {
        return Ok(());
    }
    Err(format!(
        "there is another provider named `{}`; add `--name` with a name for this one",
        new.name
    ))
}

/// Whether `value` is one of the keys that `there` has in `secrets`.
fn has_key(there: &Value, secrets: &SecretsFile, value: &str) -> bool {
    keys_of(there)
        .filter(|key| key["source"] == "secret" && key["on"] == true)
        .filter_map(|key| secrets.get(key["name"].as_str()?))
        .any(|kept| kept == value)
}

/// The name to keep `value` under for `name`, which ends with `what`:
/// `GROQ_API_KEY` for the key of a provider, or with a number after it when
/// `secrets` has another value there.
pub fn free_name(name: &str, what: &str, secrets: &SecretsFile, value: &str) -> String {
    let mut base: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if base.starts_with(|c: char| c.is_ascii_digit()) {
        base.insert(0, '_');
    }
    base.push_str(what);
    let mut found = base.clone();
    let mut number = 1;
    while secrets.get(&found).is_some_and(|kept| kept != value) {
        number += 1;
        found = format!("{base}_{number}");
    }
    found
}

/// The provider `name` of the admin API's `services`.
fn entry<'a>(services: &'a Value, name: &str) -> Option<&'a Value> {
    services
        .as_array()?
        .iter()
        .find(|entry| entry["name"] == name)
}

/// How the settings file names the key `key`, a name that `provider list`
/// shows, of the provider `name`.
pub fn key_reference(services: &Value, name: &str, key: &str) -> Result<String, String> {
    let service = entry(services, name).ok_or_else(|| not_there(name))?;
    keys_of(service)
        .filter(|there| there["on"] == true && there["name"] == key)
        .find_map(|there| there["key"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| {
            format!(
                "`{name}` has no key named `{}`; `speakmux provider list` shows them",
                key.escape_debug()
            )
        })
}

fn keys_of(service: &Value) -> impl Iterator<Item = &Value> {
    service["keys"].as_array().into_iter().flatten()
}

/// The models of `service` on each side, a line for each after a line end.
fn models_of(service: &Value) -> String {
    let name = service["name"].as_str().unwrap_or_default();
    [("stt", "Speech to text "), ("tts", "Text to speech ")]
        .into_iter()
        .filter_map(|(side, shown)| {
            let models: Vec<String> = service["models"]
                .as_array()?
                .iter()
                .filter(|model| model["side"] == side)
                .filter_map(|model| Some(format!("{name}/{}", model["id"].as_str()?)))
                .collect();
            (!models.is_empty()).then(|| format!("\n  {shown} {}", models.join(", ")))
        })
        .collect()
}

/// What is known of the key `key` of a provider.
fn key_state(key: &Value) -> String {
    if key["on"] == false {
        return "turned off".to_owned();
    }
    if key["set"] == false {
        return "has no value".to_owned();
    }
    let at = key["test"]["tested_at"]
        .as_u64()
        .map(ago)
        .unwrap_or_default();
    match key["test"]["result"].as_str() {
        Some("works") => format!("works, tested {at}"),
        Some("rejected") => format!("was rejected, tested {at}"),
        Some("unknown") => format!("the last test, {at}, could not tell"),
        _ => "not tested".to_owned(),
    }
}

/// The name of `key` and its last characters.
fn key_name(key: &Value) -> String {
    let name = key["name"].as_str().unwrap_or_default();
    let variable = if key["source"] == "env" {
        " (environment variable)"
    } else {
        ""
    };
    match key["last_four"].as_str() {
        Some(last) => format!("{name} ...{last}{variable}"),
        None => format!("{name}{variable}"),
    }
}

/// Says what of its own API the provider `name` lets apps reach: `reach` is
/// `off`, `speech` or `all`.
pub fn passthrough(config: &Path, name: &str, reach: &str) -> ExitCode {
    run_command(async {
        let gateway = Gateway::open(config).await?;
        let services = gateway.get("/services").await?;
        entry(&services, name).ok_or_else(|| not_there(name))?;
        let change = json!({ "op": "service_passthrough", "service": name, "passthrough": reach });
        gateway.change(&[change]).await?;
        say(&match reach {
            "off" => format!("Apps no longer reach the own API of `{name}`."),
            "all" => format!(
                "Apps with leave reach every address of `{name}` at {}/passthrough/{name}/, with \
                 your key there: also those that change or delete what your account holds.\n{LEAVE}",
                gateway.url()
            ),
            _ => format!(
                "Apps with leave reach the speech endpoints of `{name}` at \
                 {}/passthrough/{name}/.\n{LEAVE}",
                gateway.url()
            ),
        });
        Ok(ExitCode::SUCCESS)
    })
}

/// Who has leave.
const LEAVE: &str = "Keys of the settings file have leave. `speakmux key passthrough NAME on` \
                     gives it to the key of an app.";

/// Prints the providers of the settings file `config`, as JSON with
/// `as_json`. It calls none of them.
pub fn list(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let services = Gateway::open(config).await?.get("/services").await?;
        if as_json {
            say(&pretty(&services));
            return Ok(ExitCode::SUCCESS);
        }
        let shown: Vec<String> = services
            .as_array()
            .into_iter()
            .flatten()
            .map(listed)
            .collect();
        say(&if shown.is_empty() {
            "There is no provider yet. `speakmux provider add` adds one.".to_owned()
        } else {
            shown.join("\n\n")
        });
        Ok(ExitCode::SUCCESS)
    })
}

fn listed(service: &Value) -> String {
    let kind = service["kind"].as_str().unwrap_or_default();
    let mut text = format!(
        "{} ({})",
        service["name"].as_str().unwrap_or_default(),
        shown_name(kind)
    );
    if let Some(address) = service["base_url"].as_str() {
        text.push_str(&format!("\n  Address         {address}"));
    }
    if let Some(proxy) = service["proxy"].as_str() {
        text.push_str(&format!("\n  Proxy           {proxy}"));
    }
    if let Some(reach) = service["passthrough"]
        .as_str()
        .filter(|reach| *reach != "off")
    {
        text.push_str(&format!("\n  Pass-through    {reach}"));
    }
    for key in keys_of(service) {
        let proxy = key["proxy"]
            .as_str()
            .map_or_else(String::new, |proxy| format!(", proxy {proxy}"));
        text.push_str(&format!(
            "\n  Key             {}: {}{proxy}",
            key_name(key),
            key_state(key)
        ));
    }
    text + &models_of(service)
}

/// Tests the keys of the provider `name`, or of every one, with calls that
/// cost nothing. Exit code 1 when a key does not work.
pub fn test(config: &Path, name: Option<&str>) -> ExitCode {
    run_command(async {
        let gateway = Gateway::open(config).await?;
        let services = gateway.get("/services").await?;
        let chosen: Vec<&Value> = match name {
            Some(name) => vec![entry(&services, name).ok_or_else(|| not_there(name))?],
            None => services.as_array().into_iter().flatten().collect(),
        };
        if chosen.is_empty() {
            return Err("there is no provider yet; `speakmux provider add` adds one".to_owned());
        }
        let mut works = true;
        for service in chosen {
            let name = service["name"].as_str().unwrap_or_default();
            if keys_of(service).next().is_none() {
                say(&format!("{name}  needs no key"));
            }
            for key in keys_of(service).filter(|key| key["on"] == true) {
                let saved = json!({ "service": name, "key": key["key"] });
                let line = match gateway.post("/keys/test", Some(&saved)).await {
                    Ok(tested) => {
                        works &= tested["result"] != "rejected" && tested["result"] != "unknown";
                        result(&tested)
                    }
                    Err(problem) => {
                        works = false;
                        problem
                    }
                };
                say(&format!("{name}  {}: {line}", key_name(key)));
            }
        }
        Ok(if works {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    })
}

/// What the test `tested` of a key found.
fn result(tested: &Value) -> String {
    let message = tested["message"].as_str().unwrap_or_default();
    match tested["result"].as_str() {
        Some("works") => match tested["models"]["models"].as_array() {
            Some(models) => {
                let models: Vec<&str> = models.iter().filter_map(|m| m["id"].as_str()).collect();
                format!("works, with {}", models.join(", "))
            }
            None => "works".to_owned(),
        },
        Some("rejected") => format!("was rejected: {message}"),
        Some("not_offered") => "cannot be tested without a cost".to_owned(),
        _ => format!("could not be tested: {message}"),
    }
}

fn not_there(name: &str) -> String {
    format!(
        "there is no provider `{}`; `speakmux provider list` shows them",
        name.escape_debug()
    )
}

/// Removes the provider `name`, after a question unless `sure`. One that a
/// route uses stays. Its keys stay in the secrets file.
pub fn remove(config: &Path, name: &str, sure: bool) -> ExitCode {
    run_command(async {
        let has_key = {
            let gateway = Gateway::open(config).await?;
            let services = gateway.get("/services").await?;
            let there = entry(&services, name).ok_or_else(|| not_there(name))?;
            let routes = routes_with(&gateway.get("/routes").await?, name);
            if !routes.is_empty() {
                return Err(format!(
                    "`{name}` is used by {}, so it stays. Take it out there first, on the web \
                     page or in the settings file.",
                    routes.join(", ")
                ));
            }
            keys_of(there).next().is_some()
        };
        if !sure && !ask::yes(&format!("Remove the provider {name}?"), false, "`--yes`")? {
            say("Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
        // Opened again: nothing is held while the question waits.
        let gateway = Gateway::open(config).await?;
        gateway
            .change(&[json!({ "op": "remove_service", "name": name })])
            .await?;
        say(&format!(
            "The provider {name} is removed. {}",
            if has_key {
                "Its key stays in `secrets.toml` until you take it out."
            } else {
                "The models that were downloaded stay until `speakmux model remove`."
            }
        ));
        Ok(ExitCode::SUCCESS)
    })
}

/// The routes that have a target of the provider `name`.
fn routes_with(routes: &Value, name: &str) -> Vec<String> {
    let of_provider = |target: &Value| {
        let entry = target.as_str().and_then(|target| target.split_once('/'));
        entry.is_some_and(|(entry, _)| entry == name)
    };
    fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
        value[key].as_array().into_iter().flatten()
    }
    routes
        .as_array()
        .into_iter()
        .flatten()
        .filter(|route| list(route, "steps").any(|step| list(step, "targets").any(of_provider)))
        .filter_map(|route| Some(format!("the route `{}`", route["name"].as_str()?)))
        .collect()
}

/// Copies the keys that the settings file `config` takes from environment
/// variables into the secrets file, and names them there, after a question
/// unless `sure`.
pub fn import_keys(config: &Path, sure: bool) -> ExitCode {
    run_command(async {
        say(&match import(config, sure).await? {
            Imported::NoneNamed => {
                "The settings name no environment variable, so there is nothing to copy.".to_owned()
            }
            Imported::Declined => "Nothing was changed.".to_owned(),
            Imported::Copied(names) => format!(
                "Copied {names}. The gateway can now run in the background: `speakmux start`."
            ),
        });
        Ok(ExitCode::SUCCESS)
    })
}

/// What came of [`import`].
pub enum Imported {
    /// The settings name no environment variable.
    NoneNamed,
    /// The answer was no.
    Declined,
    /// The variables with these names were copied.
    Copied(String),
}

/// [`import_keys`], without the output.
///
/// # Errors
///
/// The one problem: a variable is not set in this terminal, for example.
/// Nothing is copied then.
pub async fn import(config: &Path, sure: bool) -> Result<Imported, String> {
    let shown = config.display().to_string();
    let text = read(config, &shown).map_err(|problems| problems.join("\n"))?;
    let settings = load(&text, &shown).map_err(|errors| {
        let lines: Vec<String> = errors.into_iter().map(|error| error.to_string()).collect();
        lines.join("\n")
    })?;
    let mut there = Vec::new();
    let mut missing = Vec::new();
    for name in settings.environment_variables() {
        match std::env::var(name) {
            Ok(value) if !value.trim().is_empty() => there.push((name, value)),
            _ => missing.push(name),
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "the settings name environment variables that are not set in this terminal, so \
             nothing was copied: {}. Set them and run the command again.",
            missing.join(", ")
        ));
    }
    if there.is_empty() {
        return Ok(Imported::NoneNamed);
    }
    let names: Vec<&str> = there.iter().map(|(name, _)| *name).collect();
    let names = names.join(", ");
    let question =
        format!("Copy {names} from this terminal into `secrets.toml`, and use them from there?");
    if !sure && !ask::yes(&question, true, "`--yes`")? {
        return Ok(Imported::Declined);
    }
    let changes: Vec<Value> = there
        .iter()
        .map(|(name, value)| json!({ "op": "import_key", "name": name, "value": value }))
        .collect();
    Gateway::open(config).await?.change(&changes).await?;
    Ok(Imported::Copied(names))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_gets_the_first_name_that_is_free() {
        let mut secrets = SecretsFile::default();
        assert_eq!(free_name("groq", "_API_KEY", &secrets, "a"), "GROQ_API_KEY");
        secrets.set("GROQ_API_KEY", "a");
        assert_eq!(free_name("groq", "_API_KEY", &secrets, "a"), "GROQ_API_KEY");
        assert_eq!(
            free_name("groq", "_API_KEY", &secrets, "b"),
            "GROQ_API_KEY_2"
        );
        secrets.set("GROQ_API_KEY_2", "b");
        assert_eq!(
            free_name("groq", "_API_KEY", &secrets, "c"),
            "GROQ_API_KEY_3"
        );
        assert_eq!(
            free_name("my-server.2", "_API_KEY", &secrets, "c"),
            "MY_SERVER_2_API_KEY"
        );
        assert_eq!(
            free_name("11labs", "_API_KEY", &secrets, "c"),
            "_11LABS_API_KEY"
        );
    }

    #[test]
    fn a_route_that_uses_a_provider_is_found() {
        let routes = json!([
            { "name": "a", "steps": [{ "targets": ["groq/x"] }] },
            { "name": "b", "steps": [
                { "targets": ["groq2/x"] },
                { "targets": ["deepgram/x"] },
            ] },
        ]);
        assert_eq!(routes_with(&routes, "groq"), ["the route `a`"]);
        assert_eq!(routes_with(&routes, "deepgram"), ["the route `b`"]);
        assert!(routes_with(&routes, "gnani").is_empty());
    }
}
