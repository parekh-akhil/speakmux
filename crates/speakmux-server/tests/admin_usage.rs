//! The usage log: each speech request is kept without its text, audio or
//! keys, priced from the manifest, and read back by Activity, Usage and the
//! export.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use serde_json::{Value, json};
use server_common::{KEY, KEY_VARIABLE, Running, browser, client, env, error_answer};
use server_replay::{TRANSCRIPTIONS, form, header};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::Provider;
use speakmux_core::speech::{
    ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest, Voice,
};
use speakmux_server::admin::Admin;
use speakmux_server::{ConfigFile, app, check};

const PASSWORD: &str = "correct horse battery staple";
const GROQ_VARIABLE: &str = "ZQ_GROQ_KEY";
const GROQ_KEY: &str = "zq-groq-key-0123456789";
const SPOKEN: &str = "The weather in Mumbai is warm today.";

/// A Groq that hears 90 seconds of English and speaks with Troy.
struct FakeGroq;

#[async_trait]
impl SttProvider for FakeGroq {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        Ok(Transcript {
            provider_requests: Vec::new(),
            text: "zq-heard-words".to_owned(),
            language: Some("english".to_owned()),
            duration_seconds: Some(90.0),
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
        })
    }
}

#[async_trait]
impl TtsProvider for FakeGroq {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::from_static(b"spoken"),
            format: request.format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(vec![Voice {
            id: "troy".to_owned(),
            name: "Troy".to_owned(),
            languages: vec!["en".to_owned()],
        }])
    }
}

/// A gateway with a `groq` entry served by [`FakeGroq`], the chain
/// `listen`, the admin API and `extra`, and a browser signed in to it.
struct Gateway {
    server: Running,
    browser: reqwest::Client,
    _folder: tempfile::TempDir,
}

impl Gateway {
    async fn start(extra: &str) -> Self {
        let text = format!(
            "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = 1048576\n\n\
             [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
             [providers.groq]\ncredentials = [\"env:{GROQ_VARIABLE}\"]\n\n\
             [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
             [[chains.listen.steps]]\ntargets = [\"groq/whisper-large-v3-turbo\"]\n\n{extra}"
        );
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("config.toml");
        std::fs::write(&config, &text).unwrap();
        let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let fake = || Provider {
            stt: Some(Arc::new(FakeGroq) as Arc<dyn SttProvider>),
            tts: Some(Arc::new(FakeGroq) as Arc<dyn TtsProvider>),
        };
        let opened = Admin::open(store, false, Some(config)).unwrap();
        let code = opened.setup_code.clone().unwrap();
        let state = check(file, &env(&[(GROQ_VARIABLE, GROQ_KEY)]))
            .unwrap()
            .with_providers(|providers| providers.with("groq", Strategy::Ordered, vec![fake()]))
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
            server,
            browser,
            _folder: folder,
        }
    }

    /// Sends a transcription of the clip that names `model`, as an app.
    async fn transcribe(&self, model: &str) -> reqwest::Response {
        client()
            .post(self.server.url(TRANSCRIPTIONS))
            .header("authorization", format!("Bearer {KEY}"))
            .multipart(form(&[("model", model), ("language", "en")]))
            .send()
            .await
            .unwrap()
    }

    /// Reads `path` of the admin API, and checks that no secret is in it.
    async fn read(&self, path: &str) -> Value {
        let text = self.read_text(path).await;
        serde_json::from_str(&text).unwrap()
    }

    async fn read_text(&self, path: &str) -> String {
        let response = self
            .browser
            .get(self.server.url(&format!("/admin/api{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{path}");
        let text = response.text().await.unwrap();
        for secret in [KEY, GROQ_KEY, PASSWORD, SPOKEN, "zq-heard-words"] {
            assert!(!text.contains(secret), "{path}: {text}");
        }
        text
    }

    /// The requests of Activity, once `count` of them are kept: the log
    /// writes in batches, a second apart at most.
    async fn activity(&self, count: usize) -> Vec<Value> {
        for _ in 0..100 {
            let page = self.read("/activity").await;
            let items = page["items"].as_array().unwrap().clone();
            if items.len() >= count {
                return items;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the usage log did not keep {count} requests");
    }
}

#[tokio::test]
async fn a_transcription_is_kept_with_its_route_service_length_and_cost() {
    let gateway = Gateway::start("").await;
    assert_eq!(gateway.transcribe("listen").await.status(), 200);

    let items = gateway.activity(1).await;

    let item = &items[0];
    assert_eq!(item["source"], "app");
    assert_eq!(item["side"], "stt");
    assert_eq!(item["model"], "listen");
    assert_eq!(item["route"], "listen");
    assert_eq!(item["service"], "groq");
    assert_eq!(item["answered_model"], "whisper-large-v3-turbo");
    assert_eq!(item["outcome"], "ok");
    assert_eq!(item["status"], 200);
    assert_eq!(item["audio_seconds"], 90.0);
    assert_eq!(item["language"], "en", "the request's language comes first");
    assert_eq!(item["price_as_of"], "2026-12-11");
    // 90 seconds at $0.04 an hour of audio.
    let cost = item["cost_usd"].as_f64().unwrap();
    assert!((cost - 0.001).abs() < 1e-12, "{cost}");
    assert_eq!(item["attempts"], 1);

    let detail = gateway
        .read(&format!("/activity/{}", item["id"].as_i64().unwrap()))
        .await;
    assert_eq!(detail["request"]["id"], item["id"]);
    assert_eq!(
        detail["attempts"],
        json!([{
            "target": "groq/whisper-large-v3-turbo",
            "outcome": "ok",
            "latency_ms": detail["attempts"][0]["latency_ms"],
            "provider_status": null,
        }])
    );
}

#[tokio::test]
async fn the_playground_answers_with_its_cost_and_is_kept_as_the_playground() {
    let gateway = Gateway::start("").await;
    let answer = gateway
        .browser
        .post(gateway.server.url("/admin/api/playground/speech"))
        .json(&json!({
            "model": "groq/canopylabs/orpheus-v1-english",
            "input": SPOKEN,
            "voice": "troy",
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200);
    // 36 characters at $22 a million.
    let cost: f64 = header(&answer, "x-speakmux-cost-usd")
        .unwrap()
        .parse()
        .unwrap();
    assert!((cost - 36.0 * 22.0 / 1e6).abs() < 1e-9, "{cost}");
    assert_eq!(
        header(&answer, "x-speakmux-price-as-of").as_deref(),
        Some("2026-12-11")
    );

    let items = gateway.activity(1).await;

    assert_eq!(items[0]["source"], "playground");
    assert_eq!(items[0]["side"], "tts");
    assert_eq!(items[0]["characters"], 36);
    assert_eq!(items[0]["route"], Value::Null);
    assert_eq!(items[0]["service"], "groq");
}

#[tokio::test]
async fn the_public_api_answers_without_a_cost() {
    let gateway = Gateway::start("").await;

    let answer = gateway.transcribe("listen").await;

    assert_eq!(answer.status(), 200);
    assert_eq!(header(&answer, "x-speakmux-cost-usd"), None);
}

#[tokio::test]
async fn a_refused_request_is_kept_with_its_code_and_no_cost() {
    let gateway = Gateway::start("").await;
    gateway.transcribe("no-such-route").await;

    let items = gateway.activity(1).await;

    assert_eq!(items[0]["outcome"], "model_not_found");
    assert_eq!(items[0]["status"], 404);
    assert_eq!(items[0]["service"], Value::Null);
    assert_eq!(items[0]["cost_usd"], Value::Null);
    assert_eq!(items[0]["attempts"], 0);
}

#[tokio::test]
async fn a_model_that_may_be_a_key_is_never_kept() {
    let gateway = Gateway::start("").await;
    let secret = "sk-zq-a-key-pasted-as-the-model-0123456789";
    gateway.transcribe(secret).await;

    let items = gateway.activity(1).await;

    assert_eq!(items[0]["model"], "(model not shown)");
    let csv = gateway.read_text("/usage.csv").await;
    assert!(!csv.contains(secret), "{csv}");
}

#[tokio::test]
async fn a_request_refused_before_its_model_is_read_is_not_kept() {
    let gateway = Gateway::start("").await;
    let refused = client()
        .post(gateway.server.url(TRANSCRIPTIONS))
        .multipart(form(&[("model", "listen")]))
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), 401);
    gateway.transcribe("listen").await;

    let items = gateway.activity(1).await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;

    assert_eq!(items.len(), 1);
    assert_eq!(
        gateway.read("/activity").await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn usage_sums_the_range_by_service_model_and_day() {
    let gateway = Gateway::start("").await;
    gateway.transcribe("listen").await;
    gateway.transcribe("listen").await;
    gateway.transcribe("no-such-route").await;
    gateway.activity(3).await;

    let usage = gateway.read("/usage?offset_minutes=330").await;

    assert_eq!(usage["enabled"], true);
    assert_eq!(usage["retention_days"], 90);
    assert_eq!(usage["total"]["requests"], 3);
    assert_eq!(usage["total"]["failures"], 1);
    // Two answers of 90 seconds, and the refused upload's own length.
    let audio = usage["total"]["audio_seconds"].as_f64().unwrap();
    assert!(audio > 180.0 && audio < 200.0, "{audio}");
    assert_eq!(usage["total"]["unpriced"], 0);
    assert_eq!(usage["by_service"][0]["service"], "groq");
    assert_eq!(usage["by_service"][0]["sums"]["requests"], 2);
    assert_eq!(usage["by_service"][1]["service"], Value::Null);
    assert_eq!(usage["by_model"][0]["model"], "whisper-large-v3-turbo");
    assert_eq!(usage["by_model"][0]["side"], "stt");
    assert_eq!(usage["by_day"].as_array().unwrap().len(), 1);
    // A day starts at midnight at UTC+05:30.
    let start = usage["by_day"][0]["start"].as_u64().unwrap();
    assert_eq!((start + 19_800) % 86_400, 0);
    assert_eq!(usage["prices_as_of"], "2026-12-11");
    assert_eq!(usage["dropped"], 0);
}

#[tokio::test]
async fn the_export_is_csv_with_a_line_per_request() {
    let gateway = Gateway::start("").await;
    gateway.transcribe("listen").await;
    gateway.activity(1).await;

    let response = gateway
        .browser
        .get(gateway.server.url("/admin/api/usage.csv"))
        .send()
        .await
        .unwrap();

    assert_eq!(
        header(&response, "content-type").as_deref(),
        Some("text/csv; charset=utf-8")
    );
    assert!(
        header(&response, "content-disposition")
            .unwrap()
            .starts_with("attachment; filename=\"speakmux-usage-")
    );
    let text = response.text().await.unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].starts_with("id,time_utc,source,side,model,route,service"));
    assert!(lines[1].contains(",app,stt,listen,listen,groq,whisper-large-v3-turbo,ok,200,"));
}

#[tokio::test]
async fn activity_filters_and_pages() {
    let gateway = Gateway::start("").await;
    for _ in 0..3 {
        gateway.transcribe("listen").await;
    }
    gateway.transcribe("no-such-route").await;
    gateway.activity(4).await;

    let failed = gateway.read("/activity?outcome=failed").await;
    assert_eq!(failed["items"].as_array().unwrap().len(), 1);
    let tts = gateway.read("/activity?side=tts").await;
    assert!(tts["items"].as_array().unwrap().is_empty());

    let first = gateway.read("/activity?limit=2").await;
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    let cursor = first["next_cursor"].as_i64().unwrap();
    let second = gateway
        .read(&format!("/activity?limit=2&cursor={cursor}"))
        .await;
    assert_eq!(second["items"].as_array().unwrap().len(), 2);
    let cursor = second["next_cursor"].as_i64().unwrap();
    let last = gateway
        .read(&format!("/activity?limit=2&cursor={cursor}"))
        .await;
    assert!(last["items"].as_array().unwrap().is_empty());
    assert_eq!(last["next_cursor"], Value::Null);
}

#[tokio::test]
async fn a_query_value_it_does_not_take_is_refused_by_name() {
    let gateway = Gateway::start("").await;
    for (query, param) in [
        ("limit=0", "limit"),
        ("limit=201", "limit"),
        ("side=both", "side"),
        ("outcome=maybe", "outcome"),
        ("from=10&to=10", "from"),
        ("cursor=first", "cursor"),
        ("side=stt&side=tts", "query"),
    ] {
        let response = gateway
            .browser
            .get(gateway.server.url(&format!("/admin/api/activity?{query}")))
            .send()
            .await
            .unwrap();
        let body = error_answer(response, 400, "invalid_request").await;
        assert_eq!(body["error"]["param"], param, "{query}");
    }
    let response = gateway
        .browser
        .get(gateway.server.url("/admin/api/usage?offset_minutes=2000"))
        .send()
        .await
        .unwrap();
    error_answer(response, 400, "invalid_request").await;
    let response = gateway
        .browser
        .get(gateway.server.url("/admin/api/activity/999"))
        .send()
        .await
        .unwrap();
    error_answer(response, 404, "not_found").await;
}

#[tokio::test]
async fn a_signed_out_browser_reads_nothing() {
    let gateway = Gateway::start("").await;
    for path in ["/activity", "/activity/1", "/usage", "/usage.csv"] {
        let response = client()
            .get(gateway.server.url(&format!("/admin/api{path}")))
            .send()
            .await
            .unwrap();
        error_answer(response, 401, "not_signed_in").await;
    }
}

#[tokio::test]
async fn with_the_log_off_nothing_is_kept_and_the_pages_say_so() {
    let gateway = Gateway::start("[usage]\nenabled = false\n").await;
    gateway.transcribe("listen").await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;

    let page = gateway.read("/activity").await;
    assert_eq!(page["enabled"], false);
    assert!(page["items"].as_array().unwrap().is_empty());
    assert_eq!(gateway.read("/usage").await["enabled"], false);
}
