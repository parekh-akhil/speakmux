//! Calls of a command to the running gateway: the admin API, with the key
//! of this run.

use std::path::Path;
use std::time::Duration;

use reqwest::Method;
use serde_json::Value;
use speakmux_core::speech::http_client_from;
use speakmux_server::admin::ADMIN_API;

use crate::running::{Reach, RunNote, Seen, look};

/// How long a call may take. The gateway is on this computer and answers
/// from memory or its store.
const TIME: Duration = Duration::from_secs(10);

/// How long a command waits for a gateway that has just begun to answer.
const START: Duration = Duration::from_secs(20);

/// How often it looks meanwhile.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// The sentence for a command that needs a running gateway.
pub const NOT_RUNNING: &str =
    "speakmux is not running. Start it with `speakmux serve` in another terminal.";

/// A running gateway to call.
pub struct Gateway {
    client: reqwest::Client,
    reach: Reach,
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
        Ok(Self { client, reach })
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
            Seen::Running(Some(RunNote {
                reach: Some(reach), ..
            })) => Self::at(reach),
            Seen::Running(_) => Err(unreachable(config)),
        }
    }

    /// The start of the address of its web page and its API.
    pub fn url(&self) -> String {
        format!("http://{}", self.reach.address)
    }

    /// The answer to `GET path` of the admin API.
    ///
    /// # Errors
    ///
    /// As [`call`](Self::call).
    pub async fn get(&self, path: &str) -> Result<Value, String> {
        self.call(Method::GET, path).await
    }

    /// The answer to `POST path` of the admin API, sent without a body.
    ///
    /// # Errors
    ///
    /// As [`call`](Self::call).
    pub async fn post(&self, path: &str) -> Result<Value, String> {
        self.call(Method::POST, path).await
    }

    /// The JSON answer to a request to the admin API.
    ///
    /// # Errors
    ///
    /// One sentence: the gateway did not answer, or what it said in its
    /// error answer. It never holds the key.
    async fn call(&self, method: Method, path: &str) -> Result<Value, String> {
        let url = format!("{}{ADMIN_API}{path}", self.url());
        let request = self.client.request(method, url);
        let silent = |error: reqwest::Error| {
            let why = if error.is_timeout() {
                "it did not answer in time"
            } else {
                "the connection failed"
            };
            format!("the gateway at {} could not be asked: {why}", self.url())
        };
        let answer = request
            .bearer_auth(&self.reach.key)
            .send()
            .await
            .map_err(silent)?;
        let status = answer.status();
        let body = answer.bytes().await.map_err(silent)?;
        let body: Value = serde_json::from_slice(&body).unwrap_or_default();
        if status.is_success() {
            return Ok(body);
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(
                "the running gateway does not know this command, so it is an older speakmux: \
                 stop it and start it again"
                    .to_owned(),
            );
        }
        let said = body["error"]["message"].as_str();
        Err(said.map_or_else(
            || format!("the gateway answered with status {}", status.as_u16()),
            str::to_owned,
        ))
    }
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

/// The problem of a gateway that runs and did not say how to reach it.
pub fn unreachable(config: &Path) -> String {
    format!(
        "speakmux runs with {}, but has not said how to reach it: it is still starting, or \
         another user runs it",
        config.display()
    )
}
