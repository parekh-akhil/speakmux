//! The models each key may use: a test of a key keeps the models its
//! service lists for it; Health check and the problems of the file point out
//! a target whose key was not offered its model; and the page chooses a
//! service's models and a route's targets.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use serde_json::{Value, json};
use server_common::error_answer;
use settings_common::Gateway;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

mod settings_common;

/// A route over the `local` service, whose key the fake lists models for.
const LOCAL_ROUTE: &str = "\n[chains.local_listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
     [[chains.local_listen.steps]]\ntargets = [\"local/whisper-small\"]\n";

/// Makes the fake `local` server list `models` for its key, in place of
/// what it listed before.
async fn lists(local: &MockServer, models: &[&str]) {
    local.reset().await;
    let data: Vec<Value> = models.iter().map(|id| json!({ "id": id })).collect();
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("authorization", "Bearer zq-local-key-0123456789"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": data })))
        .mount(local)
        .await;
}

async fn test_local(gateway: &Gateway) -> Value {
    let tested = gateway
        .post(
            "/keys/test",
            &json!({ "service": "local", "key": "env:ZQ_LOCAL" }),
        )
        .await;
    assert_eq!(tested.status(), 200);
    tested.json().await.unwrap()
}

/// The target of the route `local_listen` on Health check.
async fn local_target(gateway: &Gateway) -> Value {
    let health = gateway.get("/health").await;
    health["routes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|route| route["name"] == "local_listen")
        .unwrap()["targets"][0]
        .clone()
}

#[tokio::test]
async fn a_test_keeps_the_models_the_key_may_use_and_the_next_test_replaces_them() {
    let gateway = Gateway::start().await;
    let services = gateway.get("/services").await;
    assert_eq!(services[2]["keys"][0]["models"], Value::Null);
    lists(&gateway.local, &["whisper-small", "whisper-1"]).await;

    let tested = test_local(&gateway).await;

    assert_eq!(tested["result"], "works");
    let models = &tested["models"];
    assert_eq!(models["read_at"], tested["tested_at"]);
    assert_eq!(models["per_key"], true);
    assert_eq!(
        models["models"],
        json!([
            { "id": "whisper-1", "side": null, "voices": [] },
            { "id": "whisper-small", "side": null, "voices": [] }
        ])
    );
    let services = gateway.get("/services").await;
    assert_eq!(services[2]["keys"][0]["models"], tested["models"]);

    gateway.local.reset().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not a list"))
        .mount(&gateway.local)
        .await;
    let again = test_local(&gateway).await;
    assert_eq!(again["result"], "works");
    assert_eq!(again["models"], Value::Null);
    let services = gateway.get("/services").await;
    assert_eq!(services[2]["keys"][0]["models"], Value::Null);
}

#[tokio::test]
async fn a_key_not_offered_its_model_is_flagged_until_a_test_finds_it() {
    let gateway = Gateway::start_from(false, true, LOCAL_ROUTE).await;
    assert_eq!(local_target(&gateway).await["model_offered"], Value::Null);
    let quiet = gateway.get("/problems").await;
    assert_eq!(quiet["warnings"], json!([]));

    lists(&gateway.local, &["whisper-1"]).await;
    test_local(&gateway).await;

    assert_eq!(local_target(&gateway).await["model_offered"], false);
    let problems = gateway.get("/problems").await;
    assert_eq!(problems["problems"], json!([]));
    assert_eq!(
        problems["warnings"],
        json!([{
            "code": "model_not_offered",
            "route": "local_listen",
            "message": "the key `ZQ_LOCAL` of service `local` was not offered model \
                        `whisper-small` when it was last tested, so it may not be able to use it"
        }])
    );

    lists(&gateway.local, &["whisper-1", "whisper-small"]).await;
    test_local(&gateway).await;

    assert_eq!(local_target(&gateway).await["model_offered"], true);
    assert_eq!(gateway.get("/problems").await["warnings"], json!([]));
}

#[tokio::test]
async fn the_page_chooses_a_services_models_and_a_routes_targets() {
    let gateway = Gateway::start_from(false, true, LOCAL_ROUTE).await;

    let saved = gateway
        .save(json!([
            { "op": "service_models", "service": "local", "side": "stt",
              "models": ["whisper-small", "whisper-1"] },
            { "op": "add_target", "route": "listen", "step": 0, "target": "local/whisper-1" },
            { "op": "replace_target", "route": "local_listen", "step": 0, "place": 0,
              "to": "local/whisper-1" }
        ]))
        .await;

    assert_eq!(saved.status(), 200);
    let file = gateway.file();
    assert!(
        file.contains(r#"stt_models = ["whisper-small", "whisper-1"]"#),
        "{file}"
    );
    assert!(
        file.contains(
            r#"targets = ["alpha/whisper-large-v3-turbo", "beta/whisper-large-v3-turbo", "local/whisper-1"]"#
        ),
        "{file}"
    );
    assert!(file.contains(r#"targets = ["local/whisper-1"]"#), "{file}");
    let services = gateway.get("/services").await;
    let local: Vec<&str> = services[2]["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|model| model["id"].as_str().unwrap())
        .collect();
    assert_eq!(local, ["whisper-1", "whisper-small"]);
    let routes = gateway.get("/routes").await;
    let listen = routes
        .as_array()
        .unwrap()
        .iter()
        .find(|route| route["name"] == "listen")
        .unwrap();
    assert_eq!(listen["steps"][0]["targets"][2], "local/whisper-1");

    let removed = gateway
        .save(
            json!([{ "op": "service_models", "service": "local", "side": "stt", "models": null }]),
        )
        .await;
    assert_eq!(removed.status(), 200);
    assert!(!gateway.file().contains("stt_models"));
}

#[tokio::test]
async fn a_target_twice_or_a_model_a_kind_does_not_list_is_refused() {
    let gateway = Gateway::start().await;
    let before = gateway.file();

    let twice = gateway
        .save(json!([
            { "op": "add_target", "route": "listen", "step": 0,
              "target": "alpha/whisper-large-v3-turbo" }
        ]))
        .await;
    error_answer(twice, 422, "invalid_change").await;

    let unlisted = gateway
        .save(json!([
            { "op": "service_models", "service": "alpha", "side": "stt",
              "models": ["llama-3.3-70b-versatile"] }
        ]))
        .await;
    assert_eq!(unlisted.status(), 422);
    assert_eq!(gateway.file(), before);
}

#[tokio::test]
async fn each_kind_lists_its_own_models_and_whether_a_key_test_reads_its_own_list() {
    let gateway = Gateway::start().await;
    let kinds = gateway.get("/kinds").await;
    let kind = |name: &str| {
        kinds
            .as_array()
            .unwrap()
            .iter()
            .find(|kind| kind["kind"] == name)
            .unwrap()
            .clone()
    };
    assert_eq!(
        kind("deepgram")["models"],
        json!([{ "id": "nova-3", "side": "stt" }, { "id": "aura-2", "side": "tts" }])
    );
    assert_eq!(kind("deepgram")["lists_per_key"], true);
    assert_eq!(kind("gemini")["lists_per_key"], false);
    assert_eq!(
        kind("groq")["models"][0],
        json!({ "id": "whisper-large-v3", "side": "stt" })
    );
    assert_eq!(kind("openai_compatible")["models"], json!([]));
    assert_eq!(kind("openai_compatible")["lists_per_key"], true);
}
