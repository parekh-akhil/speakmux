//! What OpenAI billed by day: the admin key of `[billing.openai]` reads
//! OpenAI's costs API, the days are kept, and Usage shows them beside the
//! estimates of the requests the `openai` entry answered.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use server_common::{KEY, KEY_VARIABLE, Running, browser, client, env};
use server_replay::{TRANSCRIPTIONS, form};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::Provider;
use speakmux_core::speech::{ProviderError, SttProvider, SttRequest, Transcript};
use speakmux_core::testkit::{PROXIED_HOST, ProxyScheme, ProxyServer};
use speakmux_server::admin::Admin;
use speakmux_server::daily_bills::read_daily_bills;
use speakmux_server::{AppState, ConfigFile, app, check};
use url::Url;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PASSWORD: &str = "correct horse battery staple";
const OPENAI_VARIABLE: &str = "ZQ_OPENAI_KEY";
const OPENAI_KEY: &str = "zq-openai-key-0123456789";
const ADMIN_VARIABLE: &str = "ZQ_OPENAI_ADMIN_KEY";
const ADMIN_KEY: &str = "zq-openai-admin-key-9876543210";
const DAY: u64 = 86_400;

/// An OpenAI that hears 60 seconds of English.
struct FakeOpenAi;

#[async_trait]
impl SttProvider for FakeOpenAi {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        Ok(Transcript {
            text: "zq-heard-words".to_owned(),
            language: Some("en".to_owned()),
            duration_seconds: Some(60.0),
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
            provider_requests: Vec::new(),
        })
    }
}

/// A gateway with an `openai` entry served by [`FakeOpenAi`], the chain
/// `listen`, the admin API and `extra`, and a browser signed in to it.
struct Gateway {
    state: AppState,
    server: Running,
    browser: reqwest::Client,
    _folder: tempfile::TempDir,
}

impl Gateway {
    async fn start(extra: &str) -> Self {
        let text = format!(
            "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = 1048576\n\n\
             [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
             [providers.openai]\ncredentials = [\"env:{OPENAI_VARIABLE}\"]\n\n\
             [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
             [[chains.listen.steps]]\ntargets = [\"openai/gpt-transcribe\"]\n\n{extra}"
        );
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("config.toml");
        std::fs::write(&config, &text).unwrap();
        let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let provider = Provider {
            stt: Some(Arc::new(FakeOpenAi) as Arc<dyn SttProvider>),
            tts: None,
        };
        let opened = Admin::open(store, false, Some(config)).unwrap();
        let code = opened.setup_code.clone().unwrap();
        let state = check(
            file,
            &env(&[(OPENAI_VARIABLE, OPENAI_KEY), (ADMIN_VARIABLE, ADMIN_KEY)]),
        )
        .unwrap()
        .with_providers(|providers| providers.with("openai", Strategy::Ordered, vec![provider]))
        .with_admin(opened.admin)
        .ready()
        .await
        .unwrap();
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
            state,
            server,
            browser,
            _folder: folder,
        }
    }

    /// Sends a transcription to `listen`, as an app, and waits until the
    /// usage log keeps it.
    async fn transcribe(&self) {
        let answer = client()
            .post(self.server.url(TRANSCRIPTIONS))
            .header("authorization", format!("Bearer {KEY}"))
            .multipart(form(&[("model", "listen"), ("language", "en")]))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 200);
        for _ in 0..100 {
            let page = self.read("/activity").await;
            if !page["items"].as_array().unwrap().is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the usage log did not keep the request");
    }

    /// Reads `path` of the admin API, and checks that no secret is in it.
    async fn read(&self, path: &str) -> Value {
        let response = self
            .browser
            .get(self.server.url(&format!("/admin/api{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{path}");
        let text = response.text().await.unwrap();
        for secret in [KEY, OPENAI_KEY, ADMIN_KEY, PASSWORD, "zq-heard-words"] {
            assert!(!text.contains(secret), "{path}: {text}");
        }
        serde_json::from_str(&text).unwrap()
    }
}

/// Now, and the start of today in UTC.
fn today() -> (u64, u64) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    (now, now - now % DAY)
}

/// A page of OpenAI's costs API with `days`, `(start, line item, key id,
/// dollars)`.
fn costs(days: &[(u64, &str, &str, f64)]) -> Value {
    let data: Vec<Value> = days
        .iter()
        .map(|(start, line_item, key, usd)| {
            json!({ "object": "bucket", "start_time": start, "end_time": start + DAY,
                    "results": [{ "object": "organization.costs.result",
                                  "amount": { "value": usd, "currency": "usd" },
                                  "line_item": line_item, "api_key_id": key }] })
        })
        .collect();
    json!({ "object": "page", "data": data, "has_more": false, "next_page": null })
}

async fn costs_server(status: u16, body: &Value) -> (MockServer, Url) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/organization/costs"))
        .and(query_param("bucket_width", "1d"))
        .and(header("authorization", format!("Bearer {ADMIN_KEY}")))
        .respond_with(
            ResponseTemplate::new(status).set_body_raw(body.to_string(), "application/json"),
        )
        .mount(&server)
        .await;
    let base = Url::parse(&format!("{}/v1", server.uri())).unwrap();
    (server, base)
}

#[tokio::test]
async fn usage_shows_what_openai_billed_each_day_beside_the_estimates() {
    let gateway = Gateway::start(&format!(
        "[billing.openai]\nadmin_key = \"env:{ADMIN_VARIABLE}\"\n"
    ))
    .await;
    let usage = gateway.read("/usage").await;
    let billed = &usage["openai_billed"];
    assert_eq!(billed["one_key"], false);
    assert_eq!(billed["services"], json!(["openai"]));
    assert_eq!(billed["read_at"], Value::Null);
    assert_eq!(billed["days"], json!([]));

    gateway.transcribe().await;
    let (now, start) = today();
    let (_server, base) = costs_server(
        200,
        &costs(&[
            (start - DAY, "gpt-transcribe", "key_a", 0.5),
            (start, "gpt-transcribe", "key_a", 0.25),
            (start, "gpt-5 input", "key_a", 9.0),
        ]),
    )
    .await;
    // Each day OpenAI answers is kept, at zero or more.
    assert_eq!(
        read_daily_bills(&gateway.state, now, &base).await.unwrap(),
        2
    );

    let usage = gateway.read("/usage").await;
    let billed = &usage["openai_billed"];
    assert_eq!(billed["read_at"], now);
    let days = billed["days"].as_array().unwrap();
    let today_entry = days.iter().find(|day| day["start"] == start).unwrap();
    assert_eq!(
        today_entry["billed_usd"], 0.25,
        "only speech to text counts"
    );
    assert_eq!(today_entry["requests"], 1);
    // 60 seconds at $0.27 an hour.
    let estimate = today_entry["estimated_usd"].as_f64().unwrap();
    assert!((estimate - 0.0045).abs() < 1e-9, "{estimate}");
    let yesterday = days.iter().find(|day| day["start"] == start - DAY).unwrap();
    assert_eq!(yesterday["billed_usd"], 0.5);
    assert_eq!(yesterday["requests"], 0);

    // A reading again replaces the days it covers.
    let (_server, base) =
        costs_server(200, &costs(&[(start, "gpt-transcribe", "key_a", 0.75)])).await;
    read_daily_bills(&gateway.state, now + 60, &base)
        .await
        .unwrap();
    let usage = gateway.read("/usage").await;
    let days = usage["openai_billed"]["days"].as_array().unwrap();
    let today_entry = days.iter().find(|day| day["start"] == start).unwrap();
    assert_eq!(today_entry["billed_usd"], 0.75);
    assert_eq!(usage["openai_billed"]["read_at"], now + 60);
}

#[tokio::test]
async fn only_the_costs_of_the_named_key_count() {
    let gateway = Gateway::start(&format!(
        "[billing.openai]\nadmin_key = \"env:{ADMIN_VARIABLE}\"\napi_key_id = \"key_gateway\"\n"
    ))
    .await;
    let (now, start) = today();
    let (_server, base) = costs_server(
        200,
        &costs(&[
            (start, "gpt-transcribe", "key_gateway", 0.25),
            (start, "gpt-transcribe", "key_other", 4.0),
        ]),
    )
    .await;
    read_daily_bills(&gateway.state, now, &base).await.unwrap();
    let usage = gateway.read("/usage").await;
    let billed = &usage["openai_billed"];
    assert_eq!(billed["one_key"], true);
    let days = billed["days"].as_array().unwrap();
    let today_entry = days.iter().find(|day| day["start"] == start).unwrap();
    assert_eq!(today_entry["billed_usd"], 0.25);
}

#[tokio::test]
async fn a_refused_admin_key_keeps_nothing_and_never_shows_the_key() {
    let gateway = Gateway::start(&format!(
        "[billing.openai]\nadmin_key = \"env:{ADMIN_VARIABLE}\"\n"
    ))
    .await;
    let (now, _) = today();
    let (_server, base) = costs_server(
        401,
        &json!({ "error": { "message": format!("Incorrect API key provided: {ADMIN_KEY}") } }),
    )
    .await;
    let error = read_daily_bills(&gateway.state, now, &base)
        .await
        .unwrap_err()
        .to_string();
    assert!(!error.contains(ADMIN_KEY), "{error}");
    assert!(error.contains("401"), "{error}");
    let usage = gateway.read("/usage").await;
    assert_eq!(usage["openai_billed"]["days"], json!([]));
    assert_eq!(usage["openai_billed"]["read_at"], Value::Null);
}

#[tokio::test]
async fn without_billing_openai_usage_has_no_openai_bills_and_nothing_is_read() {
    let gateway = Gateway::start("").await;
    let (now, start) = today();
    let (server, base) =
        costs_server(200, &costs(&[(start, "gpt-transcribe", "key_a", 0.25)])).await;
    assert_eq!(
        read_daily_bills(&gateway.state, now, &base).await.unwrap(),
        0
    );
    assert!(server.received_requests().await.unwrap().is_empty());
    let usage = gateway.read("/usage").await;
    assert_eq!(usage["openai_billed"], Value::Null);
}

/// The bills are read through the proxy of `[billing.openai]`, not through
/// that of `[network]`.
#[tokio::test]
async fn the_bills_are_read_through_their_own_proxy() {
    let (now, start) = today();
    let (_server, base) =
        costs_server(200, &costs(&[(start, "gpt-transcribe", "key_a", 0.25)])).await;
    let bills = ProxyServer::start(ProxyScheme::Http, &base, None).await;
    let rest = ProxyServer::start(ProxyScheme::Http, &base, None).await;
    let gateway = Gateway::start(&format!(
        "[billing.openai]\nadmin_key = \"env:{ADMIN_VARIABLE}\"\nproxy = \"bills\"\n\n\
         [network]\nproxy = \"rest\"\n\n[proxies.bills]\nurl = \"{}\"\n\n\
         [proxies.rest]\nurl = \"{}\"\n",
        bills.url(),
        rest.url()
    ))
    .await;
    let port = base.port().unwrap();
    let base = Url::parse(&format!("http://{PROXIED_HOST}:{port}/v1")).unwrap();

    let read = read_daily_bills(&gateway.state, now, &base).await.unwrap();

    assert_eq!(read, 1);
    assert_eq!(bills.asked(), [format!("{PROXIED_HOST}:{port}")]);
    assert!(rest.asked().is_empty());
}
