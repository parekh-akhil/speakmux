//! Access keys for apps: made on the web page and shown once, used by an
//! app, named in Activity and Usage, turned off and on, renamed and
//! deleted, and never in an answer after the one that made them; and keys
//! required, or not, from the page.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod access_common;
mod server_common;
mod server_replay;

use access_common::{GROQ_KEY, GROQ_VARIABLE, Gateway, text};
use serde_json::{Value, json};
use server_common::{KEY, KEY_VARIABLE, client, env, error_answer};
use server_replay::{TRANSCRIPTIONS, form};
use speakmux_server::{ConfigFile, ServeError, check};

#[tokio::test]
async fn a_key_made_on_the_page_serves_an_app_that_activity_names_until_it_is_turned_off() {
    let gateway = Gateway::start(&format!("keys = [\"env:{KEY_VARIABLE}\"]")).await;

    let (id, secret) = gateway.make("Kitchen radio").await;

    let list = gateway.read("/access-keys").await;
    assert_eq!(list["required"], true);
    assert_eq!(list["may_turn_off"], true);
    assert_eq!(list["file_keys"], json!([format!("env:{KEY_VARIABLE}")]));
    assert_eq!(list["keys"][0]["name"], "Kitchen radio");
    assert_eq!(gateway.transcribe(Some(&secret)).await, 200);
    assert_eq!(gateway.transcribe(Some(KEY)).await, 200);
    assert_eq!(
        gateway.apps(2).await,
        [json!(KEY_VARIABLE), json!("Kitchen radio")]
    );

    let off = gateway.edit(id, &json!({ "on": false })).await;
    assert_eq!(off.status(), 200);
    let off: Value = off.json().await.unwrap();
    assert_eq!(off["on"], false);
    let refused = client()
        .post(gateway.server.url(TRANSCRIPTIONS))
        .header("authorization", format!("Bearer {secret}"))
        .multipart(form(&[("model", "listen")]))
        .send()
        .await
        .unwrap();
    error_answer(refused, 401, "invalid_api_key").await;

    gateway.edit(id, &json!({ "on": true })).await;
    assert_eq!(gateway.transcribe(Some(&secret)).await, 200);
    let renamed = gateway.edit(id, &json!({ "name": "Hall speaker" })).await;
    assert_eq!(renamed.status(), 200);
    assert_eq!(
        gateway.apps(3).await,
        [
            json!("Hall speaker"),
            json!(KEY_VARIABLE),
            json!("Hall speaker")
        ]
    );
    let list = gateway.read("/access-keys").await;
    assert!(list["keys"][0]["last_used_at"].as_u64().is_some());
}

#[tokio::test]
async fn a_deleted_key_is_refused_and_its_requests_keep_its_name() {
    let gateway = Gateway::start(&format!("keys = [\"env:{KEY_VARIABLE}\"]")).await;
    let (id, secret) = gateway.make("Old app").await;
    assert_eq!(gateway.transcribe(Some(&secret)).await, 200);
    gateway.apps(1).await;

    let deleted = gateway
        .send(
            reqwest::Method::DELETE,
            &format!("/access-keys/{id}"),
            &json!({}),
        )
        .await;

    assert_eq!(deleted.status(), 204);
    assert_eq!(gateway.transcribe(Some(&secret)).await, 401);
    assert_eq!(gateway.apps(1).await, [json!("Old app")]);
    let only = gateway.read("/activity?app=Old%20app").await;
    assert_eq!(only["items"].as_array().unwrap().len(), 1);
    let usage = gateway.read("/usage").await;
    assert_eq!(usage["by_app"][0]["app"], "Old app");
    assert_eq!(usage["by_app"][0]["sums"]["requests"], 1);
    let csv = gateway.read_text("/usage.csv").await;
    assert!(
        csv.lines().next().unwrap().ends_with(
            ",app,cost_basis,inr_per_usd,price_from,billed_usd,billed,streamed,first_ms,live"
        ),
        "{csv}"
    );
    assert!(csv.lines().nth(1).unwrap().contains(",Old app,"), "{csv}");
    assert!(
        gateway.read("/access-keys").await["keys"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn names_are_checked_and_a_key_that_is_not_there_is_not_found() {
    let gateway = Gateway::start(&format!("keys = [\"env:{KEY_VARIABLE}\"]")).await;
    let (id, _) = gateway.make("Kitchen radio").await;
    for (name, status, code) in [
        ("kitchen RADIO", 409, "name_taken"),
        ("   ", 400, "invalid_name"),
        ("line\nbreak", 400, "invalid_name"),
    ] {
        let answer = gateway
            .send(
                reqwest::Method::POST,
                "/access-keys",
                &json!({ "name": name }),
            )
            .await;
        error_answer(answer, status, code).await;
    }
    let unknown = gateway
        .send(
            reqwest::Method::POST,
            "/access-keys",
            &json!({ "name": "a", "on": true }),
        )
        .await;
    error_answer(unknown, 400, "invalid_request").await;
    error_answer(gateway.edit(id, &json!({})).await, 400, "invalid_request").await;
    error_answer(
        gateway.edit(id + 1, &json!({ "on": false })).await,
        404,
        "not_found",
    )
    .await;
    let not_a_number = gateway
        .send(
            reqwest::Method::PATCH,
            "/access-keys/abc",
            &json!({ "on": false }),
        )
        .await;
    error_answer(not_a_number, 404, "not_found").await;
    assert_eq!(
        gateway.read("/access-keys").await["keys"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn a_change_without_the_page_header_or_a_session_makes_no_key() {
    let gateway = Gateway::start(&format!("keys = [\"env:{KEY_VARIABLE}\"]")).await;

    let without_header = client()
        .post(gateway.server.url("/admin/api/access-keys"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "name": "sneaky" }))
        .send()
        .await
        .unwrap();
    error_answer(without_header, 403, "forbidden_origin").await;
    let signed_out = server_common::browser()
        .post(gateway.server.url("/admin/api/access-keys"))
        .json(&json!({ "name": "sneaky" }))
        .send()
        .await
        .unwrap();
    error_answer(signed_out, 401, "not_signed_in").await;

    assert!(
        gateway.read("/access-keys").await["keys"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn with_no_key_in_the_file_only_access_keys_serve_apps() {
    let gateway = Gateway::start("enabled = true").await;
    assert_eq!(gateway.read("/status").await["gateway_keys"], 0);
    assert_eq!(gateway.transcribe(None).await, 401);
    assert_eq!(gateway.transcribe(Some(KEY)).await, 401);

    let (_, secret) = gateway.make("Only app").await;

    assert_eq!(gateway.transcribe(Some(&secret)).await, 200);
    let status = gateway.read("/status").await;
    assert_eq!(status["gateway_keys"], 1);
    assert_eq!(status["checklist"][2]["done"], true);
}

#[tokio::test]
async fn keys_are_required_from_the_page_and_the_next_request_needs_one() {
    let gateway = Gateway::start("enabled = false").await;
    let (_, secret) = gateway.make("Kitchen radio").await;
    assert_eq!(gateway.transcribe(None).await, 200);
    assert_eq!(gateway.read("/access-keys").await["required"], false);

    let saved = gateway
        .save(json!([{ "op": "require_keys", "on": true }]))
        .await;

    assert_eq!(saved.status(), 200);
    let file = std::fs::read_to_string(gateway.folder.path().join("config.toml")).unwrap();
    assert!(file.contains("[server.auth]\nenabled = true\n"), "{file}");
    assert_eq!(gateway.transcribe(None).await, 401);
    assert_eq!(gateway.transcribe(Some(&secret)).await, 200);
    assert_eq!(gateway.read("/access-keys").await["required"], true);
    // The request refused for want of a key is not kept.
    assert_eq!(gateway.apps(2).await, [json!("Kitchen radio"), Value::Null]);

    gateway
        .save(json!([{ "op": "require_keys", "on": false }]))
        .await;
    assert_eq!(gateway.transcribe(None).await, 200);
}

#[tokio::test]
async fn without_an_admin_api_a_file_with_no_key_is_still_refused() {
    let text = text("enabled = true");
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };

    let refused = check(file, &env(&[(GROQ_VARIABLE, GROQ_KEY)]))
        .unwrap()
        .ready()
        .await
        .unwrap_err();

    let ServeError::Refused { problems } = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].contains("no gateway key is listed"),
        "{problems:?}"
    );
}
