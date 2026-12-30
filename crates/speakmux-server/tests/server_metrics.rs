//! `GET /metrics`: who may read it, that it counts what the usage log keeps,
//! that nothing private or made up by an app is in it, and that turning it on
//! and a reload need no restart.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use server_common::{KEY, Running, WithAdmin, browser, client, config, env, error_answer};
use server_replay::{TRANSCRIPTIONS, form};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::Provider;
use speakmux_core::speech::{ProviderError, SttProvider, SttRequest, Transcript};
use speakmux_server::{ConfigFile, app, check, serve};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const GROQ_VARIABLE: &str = "ZQ_GROQ_KEY";
const METRICS_VARIABLE: &str = "ZQ_METRICS_KEY";
const METRICS_KEY: &str = "zq-metrics-key-0123456789";
const PASSWORD: &str = "correct horse battery staple";

/// A Groq that hears 90 seconds.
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

fn secrets() -> BTreeMap<String, String> {
    env(&[
        (GROQ_VARIABLE, "zq-groq-key"),
        (METRICS_VARIABLE, METRICS_KEY),
    ])
}

/// A route `listen` to [`FakeGroq`], followed by `extra`.
fn settings(extra: &str) -> String {
    config(&format!(
        "[providers.groq]\ncredentials = [\"env:{GROQ_VARIABLE}\"]\ntts_models = []\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\
         [[chains.listen.steps]]\ntargets = [\"groq/whisper-large-v3-turbo\"]\n{extra}"
    ))
    .replace("max_request_bytes = 1024", "max_request_bytes = 1048576")
}

async fn start(extra: &str) -> Running {
    let text = settings(extra);
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };
    let fake = Provider {
        stt: Some(Arc::new(FakeGroq) as Arc<dyn SttProvider>),
        tts: None,
    };
    let state = check(file, &secrets())
        .unwrap()
        .with_providers(|providers| providers.with("groq", Strategy::Ordered, vec![fake]))
        .ready()
        .await
        .unwrap();
    Running::serve(&state, app(state.clone())).await
}

async fn read(server: &Running, key: Option<&str>) -> reqwest::Response {
    let mut request = client().get(server.url("/metrics"));
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    request.send().await.unwrap()
}

async fn transcribe(server: &Running, model: &str) -> u16 {
    let answer = client()
        .post(server.url(TRANSCRIPTIONS))
        .bearer_auth(KEY)
        .multipart(form(&[("model", model), ("prompt", "zq-prompt")]))
        .send()
        .await
        .unwrap();
    answer.status().as_u16()
}

/// The value of the line that starts with `series`.
fn value(text: &str, series: &str) -> Option<f64> {
    text.lines()
        .find_map(|line| line.strip_prefix(series)?.trim().parse().ok())
}

#[tokio::test]
async fn it_is_not_there_until_it_is_on() {
    let server = start("").await;
    error_answer(read(&server, Some(KEY)).await, 404, "not_found").await;

    let server = start("[metrics]\nenabled = false\nkey = \"env:NOT_SET\"\n").await;
    error_answer(read(&server, Some(KEY)).await, 404, "not_found").await;
}

#[tokio::test]
async fn without_a_key_only_this_computer_is_answered() {
    let server = start("[metrics]\nenabled = true\n").await;

    let answer = read(&server, None).await;
    assert_eq!(answer.status(), 200);
    assert_eq!(
        answer.headers()["content-type"],
        "text/plain; version=0.0.4; charset=utf-8"
    );
    assert!(answer.text().await.unwrap().contains("speakmux_build_info"));

    for (name, sent) in [
        ("host", "voice.example.com"),
        ("x-forwarded-for", "192.0.2.1"),
        ("origin", "https://attacker.example"),
    ] {
        let answer = client()
            .get(server.url("/metrics"))
            .header(name, sent)
            // The key of an app changes nothing.
            .bearer_auth(KEY)
            .send()
            .await
            .unwrap();
        let body = error_answer(answer, 403, "forbidden_host").await;
        assert!(body.to_string().contains("[metrics]"), "{body}");
    }
    let answer = client().post(server.url("/metrics")).body("x").send();
    error_answer(answer.await.unwrap(), 405, "method_not_allowed").await;
}

#[tokio::test]
async fn with_a_key_only_that_key_opens_it() {
    let extra = format!("[metrics]\nenabled = true\nkey = \"env:{METRICS_VARIABLE}\"\n");
    let server = start(&extra).await;

    for key in [None, Some(KEY), Some("zq-metrics-key-012345678")] {
        error_answer(read(&server, key).await, 401, "invalid_api_key").await;
    }
    let answer = client()
        .get(server.url("/metrics"))
        .header("host", "voice.example.com")
        .bearer_auth(METRICS_KEY)
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200);

    // And it opens nothing else.
    let models = client().get(server.url("/v1/models"));
    let answer = models.bearer_auth(METRICS_KEY).send().await.unwrap();
    error_answer(answer, 401, "invalid_api_key").await;
}

#[tokio::test]
async fn it_counts_requests_and_no_name_an_app_made_up() {
    // Without a store there is no usage log, and it counts all the same.
    let server = start("[metrics]\nenabled = true\n").await;

    assert_eq!(transcribe(&server, "listen").await, 200);
    assert_eq!(
        transcribe(&server, "groq/whisper-large-v3-turbo").await,
        200
    );
    for made_up in 0..30 {
        assert_eq!(
            transcribe(&server, &format!("zq-made-up-{made_up}")).await,
            404
        );
    }
    let _ = client().get(server.url("/zq-no-such-path")).send().await;

    let text = read(&server, None).await.text().await.unwrap();
    let groq = "provider=\"groq\",model=\"whisper-large-v3-turbo\"";
    for route in ["listen", "groq/whisper-large-v3-turbo"] {
        let series = format!(
            "speakmux_requests_total{{side=\"stt\",route=\"{route}\",{groq},outcome=\"ok\",source=\"app\"}}"
        );
        assert_eq!(value(&text, &series), Some(1.0), "{text}");
    }
    let audio = format!("speakmux_audio_seconds_total{{{groq}}}");
    assert_eq!(value(&text, &audio), Some(180.0));
    let cost = format!("speakmux_estimated_cost_usd_total{{side=\"stt\",{groq}}}");
    // Groq's price is 0.04 dollars an hour of audio.
    let cost = value(&text, &cost).unwrap();
    assert!((cost - 0.04 / 20.0).abs() < 1e-9, "{cost}");
    let answers = |status: u16| {
        let series = format!(
            "speakmux_http_responses_total{{path=\"/v1/audio/transcriptions\",status=\"{status}\"}}"
        );
        value(&text, &series)
    };
    assert_eq!((answers(200), answers(404)), (Some(2.0), Some(30.0)));
    for hidden in [
        "zq-made-up",
        "zq-no-such-path",
        "zq-heard-words",
        "zq-prompt",
        "zq-groq-key",
        "english",
        KEY,
        "SPEAKMUX_TEST_GATEWAY_KEY",
        // A read is not counted.
        "path=\"/metrics\"",
    ] {
        assert!(!text.contains(hidden), "{hidden}");
    }
}

#[tokio::test]
async fn it_is_turned_on_from_the_page_and_a_reload_keeps_its_numbers() {
    let text = settings("");
    let gateway = WithAdmin::start(&text, &secrets()).await;
    let page = browser();
    let setup = json!({ "code": gateway.code, "password": PASSWORD });
    let answer = page.post(gateway.url("/setup")).json(&setup).send().await;
    assert_eq!(answer.unwrap().status(), 204);
    let change = async |change: Value| {
        let state: Value = page
            .get(gateway.url("/config"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let body = json!({ "version": state["version"], "changes": [change] });
        let answer = page.post(gateway.url("/config/changes")).json(&body);
        let answer = answer.send().await.unwrap();
        assert_eq!(answer.status(), 200, "{}", answer.text().await.unwrap());
    };
    let status = async || -> Value {
        let answer = page.get(gateway.url("/metrics")).send().await.unwrap();
        answer.json().await.unwrap()
    };
    assert_eq!(
        status().await,
        json!({ "enabled": false, "path": "/metrics", "key": null, "otlp": null })
    );

    change(json!({ "op": "metrics", "on": true })).await;
    assert_eq!(status().await["enabled"], true);
    assert_eq!(
        client()
            .get(gateway.server.url("/health"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let health = "speakmux_http_responses_total{path=\"/health\",status=\"200\"}";
    let text = read(&gateway.server, None).await.text().await.unwrap();
    assert_eq!(value(&text, health), Some(1.0));

    // A new key: the numbers stay, and the key is asked for from now on.
    let key = json!({ "new_secret": { "name": "METRICS_KEY", "value": METRICS_KEY } });
    change(json!({ "op": "metrics_key", "key": key })).await;
    assert_eq!(status().await["key"], "secret:METRICS_KEY");
    error_answer(read(&gateway.server, None).await, 401, "invalid_api_key").await;
    let text = read(&gateway.server, Some(METRICS_KEY))
        .await
        .text()
        .await
        .unwrap();
    assert_eq!(value(&text, health), Some(1.0));
    let file = std::fs::read_to_string(&gateway.config).unwrap();
    assert!(
        file.contains("[metrics]\nenabled = true\nkey = \"secret:METRICS_KEY\"\n"),
        "{file}"
    );
    assert!(!file.contains(METRICS_KEY));

    change(json!({ "op": "metrics_key", "key": null })).await;
    change(json!({ "op": "metrics", "on": false })).await;
    error_answer(read(&gateway.server, Some(KEY)).await, 404, "not_found").await;
}

#[tokio::test]
async fn a_gateway_that_stops_sends_its_last_numbers() {
    let collector = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/otel/v1/metrics"))
        .and(header("api-key", METRICS_KEY))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&collector)
        .await;
    let text = settings(&format!(
        "[metrics]\nenabled = true\n[metrics.otlp]\nendpoint = \"{}/otel\"\n\
         headers = {{ \"API-Key\" = \"env:{METRICS_VARIABLE}\" }}\n",
        collector.uri()
    ));
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };

    let stop = tokio::time::sleep(Duration::from_millis(50));
    serve(file, &secrets(), stop).await.unwrap();

    collector.verify().await;
}

#[tokio::test]
async fn a_secret_that_is_not_set_stops_the_start() {
    for (extra, named) in [
        ("key = \"env:ZQ_UNSET\"\n", "`key` of `[metrics]`"),
        (
            "[metrics.otlp]\nendpoint = \"http://127.0.0.1:1\"\nheaders = { a-b = \"env:ZQ_UNSET\" }\n",
            "header `a-b` of `[metrics.otlp]`",
        ),
    ] {
        let text = settings(&format!("[metrics]\nenabled = true\n{extra}"));
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let error = check(file, &secrets()).unwrap_err().to_string();
        assert!(
            error.contains(named) && error.contains("ZQ_UNSET"),
            "{error}"
        );
    }
}
