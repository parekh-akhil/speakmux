//! Calls of a command to its gateway: the admin API of the one that runs,
//! with the key of this run, or the same API inside this process while none
//! does.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use speakmux_core::config::{ProcessEnv, WithSecrets};
use speakmux_core::speech::http_client_from;
use speakmux_server::admin::{ADMIN_API, Admin};
use speakmux_server::{ConfigFile, Inside, check};

use crate::check_config::{read, secrets};
use crate::running::{Held, NotHeld, Reach, RunNote, Seen, look, reachable};
use crate::{local_models, store};

/// How long a call may take. Most are answered from memory; a change or a
/// test of a key waits for the providers.
const TIME: Duration = Duration::from_secs(60);

/// How long speech may take: longer than any route does.
const SPEECH_TIME: Duration = Duration::from_secs(3_600);

/// How long a command waits for a gateway that has just begun to answer.
const START: Duration = Duration::from_secs(20);

/// How often it looks meanwhile.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// How often a change is made again after the web page saved another one.
const CHANGE_TRIES: u32 = 3;

/// The sentence for a command that needs a running gateway.
pub const NOT_RUNNING: &str = "speakmux is not running. Start it with `speakmux start`.";

/// A gateway to call: one that runs, or, while none does, this process with
/// the same settings.
pub struct Gateway {
    door: Door,
    /// The start of its address, now or once it runs.
    url: String,
}

enum Door {
    /// A gateway that runs.
    Running {
        client: reqwest::Client,
        reach: Reach,
    },
    /// None runs, and none can start while this has the lock.
    Inside { inside: Box<Inside>, _held: Held },
}

impl Gateway {
    /// The gateway that `reach` says how to reach. A proxy of the
    /// environment is never used: it would see the key.
    ///
    /// # Errors
    ///
    /// The one problem that the HTTP client could not be built.
    pub fn at(reach: Reach) -> Result<Self, String> {
        let builder = reqwest::Client::builder().no_proxy().timeout(TIME);
        let client = http_client_from(builder).map_err(|error| error.to_string())?;
        Ok(Self {
            url: address_of(reach.address),
            door: Door::Running { client, reach },
        })
    }

    /// The gateway that runs with the settings file `config`, once it
    /// answers.
    ///
    /// # Errors
    ///
    /// The one problem: none runs, or it cannot be reached.
    pub async fn running(config: &Path) -> Result<Self, String> {
        match seen_answering(config).await? {
            Seen::Stopped(_) => Err(NOT_RUNNING.to_owned()),
            Seen::Running(note) => Self::noted(config, note),
        }
    }

    /// The gateway of the settings file `config`, whether it runs or not.
    ///
    /// # Errors
    ///
    /// Every problem, one per line: a gateway that runs cannot be reached,
    /// or the settings of one that does not are not such that it could.
    pub async fn open(config: &Path) -> Result<Self, String> {
        match seen_answering(config).await? {
            Seen::Stopped(_) => Self::inside(config, false).await,
            Seen::Running(note) => Self::noted(config, note),
        }
    }

    /// [`open`](Self::open), able to list voices: while no gateway runs, the
    /// providers are asked for them, which takes a moment and costs nothing.
    ///
    /// # Errors
    ///
    /// As [`open`](Self::open).
    pub async fn open_with_voices(config: &Path) -> Result<Self, String> {
        match seen_answering(config).await? {
            Seen::Stopped(_) => Self::inside(config, true).await,
            Seen::Running(note) => Self::noted(config, note),
        }
    }

    fn noted(config: &Path, note: Option<RunNote>) -> Result<Self, String> {
        match note.and_then(|note| note.reach) {
            Some(reach) => Self::at(reach),
            None => Err(unreachable(config)),
        }
    }

    /// This process in place of a gateway that does not run.
    async fn inside(config: &Path, voices: bool) -> Result<Self, String> {
        let shown = config.display().to_string();
        let lines = |problems: Vec<String>| problems.join("\n");
        let text = read(config, &shown).map_err(lines)?;
        let secrets = secrets(config).map_err(lines)?;
        let env = WithSecrets {
            env: &ProcessEnv,
            secrets: &secrets,
        };
        let file = ConfigFile {
            text: &text,
            name: &shown,
        };
        let checked = check(file, &env).map_err(|error| error.to_string())?;
        let held = Held::take(config, false).map_err(|error| match error {
            NotHeld::Taken(_) => "speakmux is just starting; try again".to_owned(),
            NotHeld::Io(error) => cannot_look(config, &error),
        })?;
        let settings = checked.config();
        let url = address_of(reachable(settings.server.listen.addr()));
        let store = store::open(settings, config, &shown)?;
        let opened = Admin::open_with(
            store,
            settings.admin.allow_remote,
            Some(config.to_owned()),
            local_models::offered(),
        )
        .map_err(|error| format!("{shown}: {error}"))?;
        let inside = Inside::open(checked, opened.admin, Arc::new(ProcessEnv), voices)
            .await
            .map_err(|error| error.to_string())?;
        Ok(Self {
            url,
            door: Door::Inside {
                inside: Box::new(inside),
                _held: held,
            },
        })
    }

    /// The start of the address of its web page and its API. While it does
    /// not run, the one it will have.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Whether it runs.
    pub fn runs(&self) -> bool {
        matches!(self.door, Door::Running { .. })
    }

    /// The answer to `GET path` of the admin API.
    ///
    /// # Errors
    ///
    /// As [`call`](Self::call).
    pub async fn get(&self, path: &str) -> Result<Value, String> {
        self.call(Method::GET, path, None).await
    }

    /// The answer to `POST path` of the admin API, sent with the body
    /// `body` when there is one.
    ///
    /// # Errors
    ///
    /// As [`call`](Self::call).
    pub async fn post(&self, path: &str, body: Option<&Value>) -> Result<Value, String> {
        self.call(Method::POST, path, body).await
    }

    /// The answer to `PATCH path` of the admin API, sent with `body`.
    ///
    /// # Errors
    ///
    /// As [`call`](Self::call).
    pub async fn patch(&self, path: &str, body: &Value) -> Result<Value, String> {
        self.call(Method::PATCH, path, Some(body)).await
    }

    /// The answer to `DELETE path` of the admin API.
    ///
    /// # Errors
    ///
    /// As [`call`](Self::call).
    pub async fn delete(&self, path: &str) -> Result<Value, String> {
        self.call(Method::DELETE, path, None).await
    }

    /// Makes `changes` to the settings, all or none, and applies them. When
    /// the web page saved something meanwhile, they are made to that.
    ///
    /// # Errors
    ///
    /// The one problem: the file was changed by hand and is not in use yet,
    /// or the change cannot be made.
    pub async fn change(&self, changes: &[Value]) -> Result<(), String> {
        let mut tries = 0;
        loop {
            let state = self.get("/config").await?;
            if state["applied"] != true {
                return Err(
                    "the settings file was changed by hand and speakmux does not use it yet, so \
                     nothing was changed. `speakmux restart` uses it."
                        .to_owned(),
                );
            }
            let body = json!({ "version": state["running_version"], "changes": changes });
            let (status, answer) = self
                .send(Method::POST, "/config/changes", Some(&body))
                .await?;
            let changed = answer["error"]["code"] == "config_changed";
            if !changed || tries >= CHANGE_TRIES {
                return result(status, answer).map(drop);
            }
            tries += 1;
        }
    }

    /// A request to the admin API of a gateway that runs, for an answer that
    /// is not JSON or may take long.
    ///
    /// # Errors
    ///
    /// The one problem that none runs.
    pub fn request(&self, method: Method, path: &str) -> Result<reqwest::RequestBuilder, String> {
        match &self.door {
            Door::Inside { .. } => Err(NOT_RUNNING.to_owned()),
            Door::Running { client, reach } => Ok(client
                .request(method, format!("{}{ADMIN_API}{path}", self.url))
                .timeout(SPEECH_TIME)
                .bearer_auth(&reach.key)),
        }
    }

    /// The JSON answer to a request to the admin API.
    ///
    /// # Errors
    ///
    /// One sentence: the gateway did not answer, or what it said in its
    /// error answer. It never holds the key.
    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, String> {
        let (status, answer) = self.send(method, path, body).await?;
        result(status, answer)
    }

    /// The status and the JSON of the answer to a request.
    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(StatusCode, Value), String> {
        let (status, answer) = match &self.door {
            Door::Inside { inside, .. } => {
                let body = body.map(|body| body.to_string().into_bytes());
                inside.call(method, path, body).await
            }
            Door::Running { client, reach } => {
                let silent = |error: reqwest::Error| {
                    let why = if error.is_timeout() {
                        "it did not answer in time"
                    } else {
                        "the connection failed"
                    };
                    format!("the gateway at {} could not be asked: {why}", self.url)
                };
                let mut request = client
                    .request(method, format!("{}{ADMIN_API}{path}", self.url))
                    .bearer_auth(&reach.key);
                if let Some(body) = body {
                    request = request.json(body);
                }
                let answer = request.send().await.map_err(silent)?;
                (answer.status(), answer.bytes().await.map_err(silent)?)
            }
        };
        Ok((status, serde_json::from_slice(&answer).unwrap_or_default()))
    }
}

/// The start of the URLs of a gateway at `address`.
fn address_of(address: SocketAddr) -> String {
    format!("http://{address}")
}

/// `answer`, or the sentence of an error answer.
fn result(status: StatusCode, answer: Value) -> Result<Value, String> {
    if status.is_success() {
        return Ok(answer);
    }
    let error = &answer["error"];
    if status == StatusCode::NOT_FOUND && error["message"].as_str().is_none_or(is_no_endpoint) {
        return Err(
            "the running gateway does not know this command, so it is an older speakmux: \
             `speakmux restart` starts the new one"
                .to_owned(),
        );
    }
    if let Some(problems) = answer["problems"].as_array() {
        let lines: Vec<&str> = problems.iter().filter_map(Value::as_str).collect();
        return Err(lines.join("\n"));
    }
    let said = error["message"].as_str();
    Err(said.map_or_else(
        || format!("the gateway answered with status {}", status.as_u16()),
        str::to_owned,
    ))
}

/// Whether an error answer says that a path does not exist, and not that
/// what it names does not.
fn is_no_endpoint(message: &str) -> bool {
    message.contains("no endpoint")
}

/// What a look finds, once a gateway that is starting answers or
/// [`START`] is over.
///
/// # Errors
///
/// The one problem that the lock could not be asked.
pub async fn seen_answering(config: &Path) -> Result<Seen, String> {
    let until = tokio::time::Instant::now() + START;
    loop {
        let seen = look(config).map_err(|error| cannot_look(config, &error))?;
        let starting = matches!(
            &seen,
            Seen::Running(None | Some(RunNote { reach: None, .. }))
        );
        if !starting || tokio::time::Instant::now() >= until {
            return Ok(seen);
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// The problem that nobody can say whether a gateway runs with `config`.
pub fn cannot_look(config: &Path, error: &std::io::Error) -> String {
    format!(
        "{}: whether speakmux runs with this file could not be found out: {error}",
        config.display()
    )
}

/// The problem of a lock that is held by a program that does not say how to
/// reach it. A command that works without a gateway, such as a download,
/// holds the lock too.
pub fn unreachable(config: &Path) -> String {
    format!(
        "speakmux runs with {}, but has not said how to reach it: it is still starting, another \
         user runs it, or another command, such as a download, is not done yet",
        config.display()
    )
}
