//! Changing settings from the web page: a batch of changes saved to the file
//! with its comments, applied to the next request without a restart; a
//! hand edit never overwritten and reloaded on demand; undo; keys pasted on
//! the page kept in the secrets file and never sent back; and the free test
//! of a key.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use serde_json::{Value, json};
use server_common::{KEY, KEY_VARIABLE, Running, browser, client, env, error_answer};
use server_replay::{TRANSCRIPTIONS, form};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::{Provider, Providers};
use speakmux_core::speech::{
    ErrorKind, ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest,
    Voice,
};
use speakmux_server::admin::Admin;
use speakmux_server::{ConfigFile, ProviderHook, app, check};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PASSWORD: &str = "correct horse battery staple";
const PASTED: &str = "zq-pasted-alpha-key-9876";

/// A service that answers with its own name, or rejects every key.
struct Fake {
    name: &'static str,
    rejects: bool,
}

#[async_trait]
impl SttProvider for Fake {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        if self.rejects {
            return Err(ProviderError::new(ErrorKind::Auth, "zq rejected"));
        }
        Ok(Transcript {
            text: self.name.to_owned(),
            language: None,
            duration_seconds: Some(3.0),
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
        })
    }
}

#[async_trait]
impl TtsProvider for Fake {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        Ok(Speech {
            audio: Bytes::from_static(b"spoken"),
            format: request.format,
            ignored: Vec::new(),
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

/// The configuration: two services, `alpha` and `beta`, tried in that
/// order by the route `listen`, and a service `local` whose key the tests
/// check against `local`.
fn text(local: &str) -> String {
    format!(
        "# The gateway of the settings tests. This comment stays.\n\
         [server]\nlisten = \"127.0.0.1:0\"\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [providers.alpha]\nkind = \"groq\" # the first one\ncredentials = [\"env:ZQ_ALPHA\"]\n\n\
         [providers.beta]\nkind = \"groq\"\ncredentials = [\"env:ZQ_BETA\"]\n\n\
         [providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{local}/v1\"\n\
         credentials = [\"env:ZQ_LOCAL\"]\n\n\
         # Transcription.\n[chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\n\
         targets = [\"alpha/whisper-large-v3-turbo\", \"beta/whisper-large-v3-turbo\"]\n"
    )
}

/// The hook that serves `alpha` and `beta` with fakes, at every reload.
fn hook(alpha_rejects: bool) -> ProviderHook {
    Arc::new(move |providers: Providers| {
        let fake = |name: &'static str, rejects: bool| {
            let fake = Arc::new(Fake { name, rejects });
            Provider {
                stt: Some(Arc::clone(&fake) as Arc<dyn SttProvider>),
                tts: Some(fake as Arc<dyn TtsProvider>),
            }
        };
        providers
            .with(
                "alpha",
                Strategy::Ordered,
                vec![fake("alpha", alpha_rejects)],
            )
            .with("beta", Strategy::Ordered, vec![fake("beta", false)])
    })
}

/// A gateway with the admin API, run from `config.toml` in a folder of its
/// own, and a browser signed in to it.
struct Gateway {
    server: Running,
    browser: reqwest::Client,
    folder: tempfile::TempDir,
    local: MockServer,
}

impl Gateway {
    async fn start() -> Self {
        Self::start_with(false, true).await
    }

    async fn start_with(alpha_rejects: bool, reloads: bool) -> Self {
        let local = MockServer::start().await;
        let text = text(&local.uri());
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("config.toml");
        std::fs::write(&config, &text).unwrap();
        let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
        let env = env(&[
            ("ZQ_ALPHA", "zq-alpha-key-0123456789"),
            ("ZQ_BETA", "zq-beta-key-0123456789"),
            ("ZQ_LOCAL", "zq-local-key-0123456789"),
            ("ZQ_ALPHA_ENV_2", "zq-alpha-env-key-2-abcd"),
        ]);
        let opened = Admin::open(store, false, Some(config)).unwrap();
        let code = opened.setup_code.clone().unwrap();
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let mut checked = check(file, &env)
            .unwrap()
            .with_provider_hook(hook(alpha_rejects));
        if reloads {
            checked = checked.reloads_with(Arc::new(env));
        }
        let state = checked.with_admin(opened.admin).ready().await.unwrap();
        let server = Running::serve(&state, app(state.clone())).await;
        let browser = browser();
        let answer = browser
            .post(server.url("/admin/api/setup"))
            .json(&json!({ "code": code, "password": PASSWORD }))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 204);
        Self {
            server,
            browser,
            folder,
            local,
        }
    }

    fn config_path(&self) -> std::path::PathBuf {
        self.folder.path().join("config.toml")
    }

    fn file(&self) -> String {
        std::fs::read_to_string(self.config_path()).unwrap()
    }

    /// Who answered a transcription through the route `listen`.
    async fn heard(&self) -> String {
        let response = client()
            .post(self.server.url(TRANSCRIPTIONS))
            .header("authorization", format!("Bearer {KEY}"))
            .multipart(form(&[("model", "listen")]))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let body: Value = response.json().await.unwrap();
        body["text"].as_str().unwrap().to_owned()
    }

    async fn get(&self, path: &str) -> Value {
        let response = self
            .browser
            .get(self.server.url(&format!("/admin/api{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{path}");
        let text = response.text().await.unwrap();
        assert!(!text.contains(PASTED), "{path}: {text}");
        serde_json::from_str(&text).unwrap()
    }

    async fn post(&self, path: &str, body: &Value) -> reqwest::Response {
        self.browser
            .post(self.server.url(&format!("/admin/api{path}")))
            .json(body)
            .send()
            .await
            .unwrap()
    }

    async fn version(&self) -> String {
        self.get("/config").await["version"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// Saves `changes` from the version of the file now.
    async fn save(&self, changes: Value) -> reqwest::Response {
        let version = self.version().await;
        self.post(
            "/config/changes",
            &json!({ "version": version, "changes": changes }),
        )
        .await
    }
}

#[tokio::test]
async fn a_reordered_route_is_saved_with_its_comments_and_the_next_request_uses_it() {
    let gateway = Gateway::start().await;
    let before = gateway.get("/config").await;
    assert_eq!(before["can_change"], true);
    assert_eq!(before["applied"], true);
    assert_eq!(before["backups"], 0);
    assert_eq!(
        before["version"],
        speakmux_core::config::version(&gateway.file())
    );
    assert_eq!(before["running_version"], before["version"]);
    assert_eq!(gateway.heard().await, "alpha");

    let saved = gateway
        .save(json!([{ "op": "move_target", "route": "listen", "step": 0, "from": 1, "to": 0 }]))
        .await;

    assert_eq!(saved.status(), 200);
    let saved: Value = saved.json().await.unwrap();
    let file = gateway.file();
    assert_eq!(saved["version"], speakmux_core::config::version(&file));
    assert_eq!(saved["restart_needed"], json!([]));
    assert_eq!(saved["backups"], 1);
    assert!(
        file.contains(
            "targets = [\"beta/whisper-large-v3-turbo\", \"alpha/whisper-large-v3-turbo\"]"
        )
    );
    assert!(file.contains("# The gateway of the settings tests. This comment stays."));
    assert!(file.contains("kind = \"groq\" # the first one"));
    assert_eq!(gateway.heard().await, "beta");
    let routes = gateway.get("/routes").await;
    assert_eq!(
        routes[0]["steps"][0]["targets"][0],
        "beta/whisper-large-v3-turbo"
    );
    let after = gateway.get("/config").await;
    assert_eq!(after["applied"], true);
    assert_eq!(after["backups"], 1);
}

#[tokio::test]
async fn a_change_from_an_older_version_is_refused_and_the_hand_edit_stays() {
    let gateway = Gateway::start().await;
    let old = gateway.version().await;
    let edited = gateway
        .file()
        .replace("# Transcription.", "# Edited by hand.");
    std::fs::write(gateway.config_path(), &edited).unwrap();

    let refused = gateway
        .post(
            "/config/changes",
            &json!({ "version": old, "changes": [{ "op": "switch", "route": "listen", "switch": "retry", "on": false }] }),
        )
        .await;

    assert_eq!(refused.status(), 409);
    let body: Value = refused.json().await.unwrap();
    assert_eq!(body["error"]["code"], "config_changed");
    assert_eq!(body["version"], speakmux_core::config::version(&edited));
    assert_eq!(gateway.file(), edited);
    let state = gateway.get("/config").await;
    assert_eq!(state["applied"], false);
    assert_eq!(state["backups"], 0);
    assert_eq!(state["running_version"], old);
    assert_ne!(state["version"], old);
}

#[tokio::test]
async fn a_change_that_finds_nothing_or_leaves_a_problem_writes_nothing() {
    let gateway = Gateway::start().await;
    let file = gateway.file();

    let nothing = gateway
        .save(json!([{ "op": "route_display_name", "route": "slow", "display_name": "Slow" }]))
        .await;
    let body = error_answer(nothing, 422, "invalid_change").await;
    assert_eq!(body["error"]["message"], "there is no route `slow`");

    let problem = gateway
        .save(json!([{ "op": "remove_key", "service": "alpha", "key": "env:ZQ_ALPHA" }]))
        .await;
    assert_eq!(problem.status(), 422);
    let body: Value = problem.json().await.unwrap();
    assert_eq!(body["error"]["code"], "config_has_problems");
    let problems = body["problems"].as_array().unwrap();
    assert!(
        problems
            .iter()
            .any(|line| line.as_str().unwrap().contains("at least one `env:NAME`")),
        "{body}"
    );
    assert_eq!(gateway.file(), file);
    assert_eq!(gateway.heard().await, "alpha");

    let bad = gateway
        .post("/config/changes", &json!({ "version": 3 }))
        .await;
    error_answer(bad, 400, "invalid_request").await;
}

#[tokio::test]
async fn a_hand_edit_is_reloaded_on_demand_and_one_with_a_problem_is_not() {
    let gateway = Gateway::start().await;
    let swapped = gateway
        .file()
        .replace(
            "[\"alpha/whisper-large-v3-turbo\", \"beta/whisper-large-v3-turbo\"]",
            "[\"beta/whisper-large-v3-turbo\", \"alpha/whisper-large-v3-turbo\"]",
        )
        .replace("listen = \"127.0.0.1:0\"", "listen = \"127.0.0.1:1\"");
    std::fs::write(gateway.config_path(), &swapped).unwrap();
    assert_eq!(
        gateway.heard().await,
        "alpha",
        "nothing changes before a reload"
    );

    let reloaded = gateway.post("/config/reload", &json!({})).await;

    assert_eq!(reloaded.status(), 200);
    let reloaded: Value = reloaded.json().await.unwrap();
    assert_eq!(reloaded["restart_needed"], json!(["listen"]));
    assert_eq!(
        reloaded["version"],
        speakmux_core::config::version(&swapped)
    );
    assert_eq!(gateway.heard().await, "beta");
    assert_eq!(gateway.get("/config").await["applied"], true);

    std::fs::write(gateway.config_path(), "[chains.listen]\nkind = \"nope\"\n").unwrap();
    let refused = gateway.post("/config/reload", &json!({})).await;
    assert_eq!(refused.status(), 422);
    let body: Value = refused.json().await.unwrap();
    assert_eq!(body["error"]["code"], "config_has_problems");
    assert!(
        body["problems"][0]
            .as_str()
            .unwrap()
            .starts_with("config.toml:")
    );
    assert_eq!(
        gateway.heard().await,
        "beta",
        "the running configuration stays"
    );
    let problems = gateway.get("/problems").await;
    assert_eq!(problems["changed"], true);
}

#[tokio::test]
async fn undo_goes_back_one_save_at_a_time() {
    let gateway = Gateway::start().await;
    let original = gateway.file();
    let saved = gateway
        .save(json!([
            { "op": "service_display_name", "service": "alpha", "display_name": "Alpha, the first" },
            { "op": "switch", "route": "listen", "switch": "fallback", "on": false }
        ]))
        .await;
    assert_eq!(saved.status(), 200);
    let services = gateway.get("/services").await;
    assert_eq!(services[0]["display_name"], "Alpha, the first");
    let version = gateway.version().await;

    let undone = gateway
        .post("/config/undo", &json!({ "version": version }))
        .await;

    assert_eq!(undone.status(), 200);
    let undone: Value = undone.json().await.unwrap();
    assert_eq!(undone["backups"], 0);
    assert_eq!(gateway.file(), original);
    assert_eq!(
        gateway.get("/services").await[0]["display_name"],
        Value::Null
    );
    let again = gateway
        .post("/config/undo", &json!({ "version": undone["version"] }))
        .await;
    error_answer(again, 404, "no_backup").await;
    let stale = gateway
        .post("/config/undo", &json!({ "version": version }))
        .await;
    assert_eq!(stale.status(), 409);
}

#[tokio::test]
async fn a_pasted_key_goes_to_the_private_secrets_file_and_is_never_sent_back() {
    let gateway = Gateway::start().await;

    let saved = gateway
        .save(json!([{
            "op": "add_key",
            "service": "alpha",
            "key": { "new_secret": { "name": "ALPHA_2", "value": format!("  {PASTED}\n") } }
        }]))
        .await;

    assert_eq!(saved.status(), 200);
    let saved = saved.text().await.unwrap();
    assert!(!saved.contains(PASTED));
    let file = gateway.file();
    assert!(
        file.contains("credentials = [\"env:ZQ_ALPHA\", \"secret:ALPHA_2\"]"),
        "{file}"
    );
    assert!(!file.contains(PASTED));
    let secrets_path = gateway.folder.path().join("secrets.toml");
    let secrets = std::fs::read_to_string(&secrets_path).unwrap();
    assert!(
        secrets.contains(&format!("ALPHA_2 = \"{PASTED}\"")),
        "{secrets}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&secrets_path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    let keys = gateway.get("/services").await[0]["keys"].clone();
    assert_eq!(keys[1]["key"], "secret:ALPHA_2");
    assert_eq!(keys[1]["source"], "secret");
    assert_eq!(keys[1]["on"], true);
    assert_eq!(keys[1]["set"], true);
    assert_eq!(keys[1]["last_four"], "9876");
    assert!(keys[1]["added_at"].as_u64().is_some());
    assert_eq!(keys[0]["key"], "env:ZQ_ALPHA");
    assert_eq!(keys[0]["source"], "env");
    assert_eq!(keys[0]["added_at"], Value::Null);

    let off = gateway
        .save(json!([{ "op": "remove_key", "service": "alpha", "key": "secret:ALPHA_2" }]))
        .await;
    assert_eq!(off.status(), 200);
    let keys = gateway.get("/services").await[0]["keys"].clone();
    assert_eq!(keys.as_array().unwrap().len(), 2);
    assert_eq!(keys[1]["key"], "secret:ALPHA_2");
    assert_eq!(keys[1]["on"], false);
    assert!(
        std::fs::read_to_string(&secrets_path)
            .unwrap()
            .contains("ALPHA_2")
    );

    let on = gateway
        .save(json!([{ "op": "add_key", "service": "alpha", "key": { "secret": "ALPHA_2" } }]))
        .await;
    assert_eq!(on.status(), 200);
    assert_eq!(gateway.get("/services").await[0]["keys"][1]["on"], true);

    let taken = gateway
        .save(json!([{
            "op": "add_key",
            "service": "beta",
            "key": { "new_secret": { "name": "ALPHA_2", "value": "zq-another-value-0000" } }
        }]))
        .await;
    let body = error_answer(taken, 422, "invalid_change").await;
    assert!(!body.to_string().contains("zq-another"));
}

#[tokio::test]
async fn a_new_service_is_added_with_a_key_from_the_environment() {
    let gateway = Gateway::start().await;
    let saved = gateway
        .save(json!([{
            "op": "add_service",
            "name": "alpha_two",
            "kind": "groq",
            "display_name": "Alpha, second account",
            "key": { "env": "ZQ_ALPHA_ENV_2" }
        }]))
        .await;
    assert_eq!(saved.status(), 200);
    let file = gateway.file();
    let added = file.find("[providers.alpha_two]").unwrap();
    assert!(added < file.find("# Transcription.").unwrap(), "{file}");
    let services = gateway.get("/services").await;
    let names: Vec<&str> = services
        .as_array()
        .unwrap()
        .iter()
        .map(|service| service["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["alpha", "alpha_two", "beta", "local"]);
    assert_eq!(services[1]["keys"][0]["last_four"], "abcd");
}

#[tokio::test]
async fn a_key_is_tested_for_free_and_the_result_is_kept() {
    let gateway = Gateway::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("authorization", "Bearer zq-local-key-0123456789"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [] })))
        .mount(&gateway.local)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(
            ResponseTemplate::new(401).set_body_json(json!({ "error": { "message": "bad key" } })),
        )
        .mount(&gateway.local)
        .await;

    let saved = gateway
        .post(
            "/keys/test",
            &json!({ "service": "local", "key": "env:ZQ_LOCAL" }),
        )
        .await;
    assert_eq!(saved.status(), 200);
    let saved: Value = saved.json().await.unwrap();
    assert_eq!(saved["result"], "works");
    let services = gateway.get("/services").await;
    let local = &services[2]["keys"][0];
    assert_eq!(local["test"]["result"], "works");
    assert_eq!(local["test"]["tested_at"], saved["tested_at"]);

    let new = gateway
        .post(
            "/keys/test",
            &json!({
                "kind": "openai_compatible",
                "base_url": format!("{}/v1", gateway.local.uri()),
                "key": { "new_secret": { "name": "NEW", "value": PASTED } }
            }),
        )
        .await;
    assert_eq!(new.status(), 200);
    let new = new.text().await.unwrap();
    assert!(!new.contains(PASTED));
    let new: Value = serde_json::from_str(&new).unwrap();
    assert_eq!(new["result"], "rejected");

    let unknown = gateway
        .post(
            "/keys/test",
            &json!({ "service": "nope", "key": "env:ZQ_LOCAL" }),
        )
        .await;
    error_answer(unknown, 422, "invalid_change").await;
}

#[tokio::test]
async fn health_carries_over_a_save_for_the_targets_that_stay() {
    let gateway = Gateway::start_with(true, true).await;
    assert_eq!(gateway.heard().await, "beta");
    let resting = |health: &Value| {
        health["routes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|route| route["name"] == "listen")
            .unwrap()["targets"][0]["state"]
            .clone()
    };
    assert_eq!(resting(&gateway.get("/health").await), "resting");

    let saved = gateway
        .save(json!([{ "op": "route_display_name", "route": "listen", "display_name": "Listen" }]))
        .await;

    assert_eq!(saved.status(), 200);
    assert_eq!(resting(&gateway.get("/health").await), "resting");
}

#[tokio::test]
async fn a_gateway_that_cannot_reload_says_so() {
    let gateway = Gateway::start_with(false, false).await;
    let state = gateway.get("/config").await;
    assert_eq!(state["can_change"], false);
    let refused = gateway.save(json!([])).await;
    error_answer(refused, 409, "not_reloadable").await;
    let kinds = gateway.get("/kinds").await;
    let listed: Vec<_> = kinds
        .as_array()
        .unwrap()
        .iter()
        .map(|kind| (kind["kind"].clone(), kind["needs_base_url"].clone()))
        .collect();
    assert_eq!(
        listed,
        [
            (json!("deepgram"), json!(false)),
            (json!("gemini"), json!(false)),
            (json!("groq"), json!(false)),
            (json!("openai_compatible"), json!(true)),
        ]
    );
    assert_eq!(kinds[2]["name"], "Groq");
}
