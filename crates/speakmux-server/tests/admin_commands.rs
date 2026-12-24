//! What the `speakmux` commands may do with the key of a run, and that
//! nobody else may: not a browser, not an app, not an old or wrong key.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use std::time::Duration;

use reqwest::{Method, Response};
use serde_json::{Value, json};
use server_common::{KEY, WithAdmin, browser, client, config, env, error_answer};

const PASSWORD: &str = "correct horse battery staple";

/// A started gateway that takes commands, and the key of its run.
async fn taking_commands() -> (WithAdmin, String) {
    let gateway = WithAdmin::start(&config(""), &env(&[])).await;
    let key = gateway.admin.take_commands(gateway.server.addr).unwrap();
    (gateway, key)
}

async fn send(gateway: &WithAdmin, method: Method, path: &str, key: &str) -> Response {
    let request = client().request(method, gateway.url(path));
    request.bearer_auth(key).send().await.unwrap()
}

async fn setup_link(gateway: &WithAdmin, key: &str) -> Value {
    let answer = send(gateway, Method::POST, "/setup-link", key).await;
    assert_eq!(answer.status(), 200);
    let mut body: Value = answer.json().await.unwrap();
    body["link"].take()
}

#[tokio::test]
async fn a_command_reads_and_changes_without_a_session() {
    let (gateway, key) = taking_commands().await;

    let status = send(&gateway, Method::GET, "/status", &key).await;
    let reload = send(&gateway, Method::POST, "/config/reload", &key).await;

    assert_eq!(status.status(), 200);
    assert!(status.headers().get("set-cookie").is_none());
    assert_eq!(reload.status(), 200);
    gateway.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_wrong_or_old_key_is_refused() {
    let (gateway, old) = taking_commands().await;
    let new = gateway.admin.take_commands(gateway.server.addr).unwrap();
    assert!(new.starts_with("smxrun_"));

    for key in [old.as_str(), "smxrun_", &format!("{new}0")] {
        let answer = send(&gateway, Method::GET, "/status", key).await;
        error_answer(answer, 401, "wrong_command_key").await;
    }
    // Neither the key of an app nor no key at all gets in this way.
    let app = send(&gateway, Method::GET, "/status", KEY).await;
    error_answer(app, 401, "not_signed_in").await;
    gateway.server.stop().await.unwrap();
}

/// A gateway that was not told to take commands has no key that fits.
#[tokio::test]
async fn a_gateway_that_takes_no_commands_refuses_every_key() {
    let gateway = WithAdmin::start(&config(""), &env(&[])).await;
    let key = format!("smxrun_{}", "0".repeat(64));

    let answer = send(&gateway, Method::GET, "/status", &key).await;

    error_answer(answer, 401, "wrong_command_key").await;
    gateway.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_wrong_key_does_not_fall_back_to_the_cookie() {
    let (gateway, key) = taking_commands().await;
    let browser = browser();
    let set_up = browser
        .post(gateway.url("/setup"))
        .json(&json!({ "code": gateway.code.clone().unwrap(), "password": PASSWORD }))
        .send()
        .await
        .unwrap();
    assert_eq!(set_up.status(), 204);
    let status = || browser.get(gateway.url("/status"));
    assert_eq!(status().send().await.unwrap().status(), 200);

    let answer = status()
        .bearer_auth(format!("{key}0"))
        .send()
        .await
        .unwrap();

    error_answer(answer, 401, "wrong_command_key").await;
    gateway.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_key_of_a_run_opens_the_admin_api_only() {
    let (gateway, key) = taking_commands().await;

    let answer = client()
        .get(gateway.server.url("/v1/models"))
        .bearer_auth(&key)
        .send()
        .await
        .unwrap();

    error_answer(answer, 401, "invalid_api_key").await;
    gateway.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_browser_that_is_signed_in_cannot_stop_the_gateway() {
    let (gateway, _key) = taking_commands().await;
    let browser = browser();
    browser
        .post(gateway.url("/setup"))
        .json(&json!({ "code": gateway.code.clone().unwrap(), "password": PASSWORD }))
        .send()
        .await
        .unwrap();

    for path in ["/stop", "/setup-link"] {
        let answer = browser.post(gateway.url(path)).send().await.unwrap();
        error_answer(answer, 403, "commands_only").await;
    }

    let asked = tokio::time::timeout(Duration::from_millis(50), gateway.admin.stop_asked()).await;
    assert!(asked.is_err(), "nobody asked it to stop");
    gateway.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_command_asks_the_gateway_to_stop() {
    let (gateway, key) = taking_commands().await;

    let answer = send(&gateway, Method::POST, "/stop", &key).await;

    assert_eq!(answer.status(), 202);
    let body: Value = answer.json().await.unwrap();
    assert_eq!(body, json!({ "shutdown_grace_ms": 10_000 }));
    let asked = tokio::time::timeout(Duration::from_secs(5), gateway.admin.stop_asked()).await;
    assert!(asked.is_ok());
    gateway.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_new_setup_link_works_in_place_of_the_last_one() {
    let (gateway, key) = taking_commands().await;
    let link = setup_link(&gateway, &key).await;
    let link = link.as_str().unwrap();
    let start = format!("http://{}/setup#code=", gateway.server.addr);
    let code = link.strip_prefix(&start).unwrap();
    let set_up = |code: String| {
        browser()
            .post(gateway.url("/setup"))
            .json(&json!({ "code": code, "password": PASSWORD }))
            .send()
    };

    let first = set_up(gateway.code.clone().unwrap()).await.unwrap();
    error_answer(first, 403, "setup_code_invalid").await;
    assert_eq!(set_up(code.to_owned()).await.unwrap().status(), 204);

    assert_eq!(setup_link(&gateway, &key).await, Value::Null);
    gateway.server.stop().await.unwrap();
}
