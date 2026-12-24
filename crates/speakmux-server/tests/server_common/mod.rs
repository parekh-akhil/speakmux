//! A server started on a port the system chooses, and a client for it.
//! Shared by the server tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::net::SocketAddr;

use axum::Router;
use serde_json::Value;
use speakmux_server::{AppState, ConfigFile, app, prepare, run};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// The gateway key of the tests, and the variable that holds it.
pub const KEY: &str = "zq-gateway-key-0123456789";
pub const KEY_VARIABLE: &str = "SPEAKMUX_TEST_GATEWAY_KEY";

/// A configuration with one gateway key, a port the system chooses and a
/// body limit of 1024 bytes, followed by `extra`.
pub fn config(extra: &str) -> String {
    server_config("", extra)
}

/// [`config`] with `settings` added to `[server]`.
pub fn server_config(settings: &str, extra: &str) -> String {
    format!(
        "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = 1024\n{settings}\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n{extra}"
    )
}

/// The environment of the tests: the gateway key and `pairs`.
pub fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut env = BTreeMap::from([(KEY_VARIABLE.to_owned(), KEY.to_owned())]);
    for (name, value) in pairs {
        env.insert((*name).to_owned(), (*value).to_owned());
    }
    env
}

/// The state of a server for `text`, with `env`.
pub async fn state(text: &str, env: &BTreeMap<String, String>) -> AppState {
    let file = ConfigFile {
        text,
        name: "config.toml",
    };
    prepare(file, env).await.unwrap()
}

/// A server that runs until it is stopped.
pub struct Running {
    pub addr: SocketAddr,
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

impl Running {
    /// Serves `router` on the address `state` says, which lets the system
    /// choose the port.
    pub async fn serve(state: &AppState, router: Router) -> Self {
        let listener = TcpListener::bind(state.server().listen.addr())
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let server = state.server().clone();
        let task = tokio::spawn(async move {
            run(listener, router, &server, async move {
                let _ = stopped.await;
            })
            .await;
        });
        Self {
            addr,
            stop: Some(stop),
            task,
        }
    }

    /// The server of `text`, with the environment of the tests.
    pub async fn start(text: &str) -> Self {
        Self::start_with(text, &env(&[])).await
    }

    /// The server of `text`, with the environment `env`.
    pub async fn start_with(text: &str, env: &BTreeMap<String, String>) -> Self {
        let state = state(text, env).await;
        Self::serve(&state, app(state.clone())).await
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    /// Asks the server to stop, without waiting for it.
    pub fn shut_down(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }

    /// Stops the server and waits until it has.
    pub async fn stop(mut self) -> Result<(), tokio::task::JoinError> {
        self.shut_down();
        self.task.await
    }
}

/// A client built the way the gateway builds its own.
pub fn client() -> reqwest::Client {
    speakmux_core::speech::http_client().unwrap()
}

/// Checks that `response` is an error answer with `status` and `code` in
/// the OpenAI shape, and returns its body.
pub async fn error_answer(response: reqwest::Response, status: u16, code: &str) -> Value {
    assert_eq!(response.status().as_u16(), status);
    let body: Value = response.json().await.unwrap();
    let error = &body["error"];
    assert_eq!(error["code"], code, "{body}");
    assert!(
        error["message"]
            .as_str()
            .is_some_and(|text| !text.is_empty())
    );
    assert!(error["type"].as_str().is_some(), "{body}");
    assert!(error.get("param").is_some(), "{body}");
    assert_eq!(body.as_object().map(serde_json::Map::len), Some(1));
    body
}

/// A server with the admin API, its store in a folder of its own and its
/// configuration written to `config.toml` there.
pub struct WithAdmin {
    pub server: Running,
    /// The setup code, while no admin password is set.
    pub code: Option<String>,
    /// The configuration file the server was started from.
    pub config: std::path::PathBuf,
    /// Its admin state.
    pub admin: speakmux_server::admin::Admin,
    /// The folder of the store and the file; it lives as long as this.
    pub folder: tempfile::TempDir,
}

impl WithAdmin {
    /// The server of `text`, with `env`, the admin API and a new store.
    pub async fn start(text: &str, env: &BTreeMap<String, String>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("config.toml");
        std::fs::write(&config, text).unwrap();
        let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
        let file = ConfigFile {
            text,
            name: "config.toml",
        };
        let checked = speakmux_server::check(file, env).unwrap();
        let allow_remote = checked.config().admin.allow_remote;
        let opened =
            speakmux_server::admin::Admin::open(store, allow_remote, Some(config.clone())).unwrap();
        let state = checked
            .with_admin(opened.admin.clone())
            .reloads_with(std::sync::Arc::new(env.clone()))
            .ready()
            .await
            .unwrap();
        let server = Running::serve(&state, app(state.clone())).await;
        Self {
            server,
            code: opened.setup_code,
            config,
            admin: opened.admin,
            folder,
        }
    }

    pub fn url(&self, path: &str) -> String {
        self.server.url(&format!("/admin/api{path}"))
    }
}

/// A client that keeps cookies, as a browser does, and sends what the
/// gateway's own page sends with a change.
pub fn browser() -> reqwest::Client {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert("x-speakmux-request", "1".parse().unwrap());
    headers.insert("sec-fetch-site", "same-origin".parse().unwrap());
    reqwest::Client::builder()
        .cookie_store(true)
        .default_headers(headers)
        .no_proxy()
        .build()
        .unwrap()
}
