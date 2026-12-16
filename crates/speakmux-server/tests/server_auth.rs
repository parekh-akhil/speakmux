//! Every path but `/health` needs a gateway key, sent as
//! `Authorization: Bearer <key>` and nothing else.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use server_common::{KEY, Running, client, config, error_answer};

/// A path no endpoint has: with a valid key it gets 404, so a 404 shows the
/// key was taken.
const PATH: &str = "/v1/no-such-endpoint";

async fn with_authorization(server: &Running, values: &[&str]) -> reqwest::Response {
    let mut request = client().get(server.url(PATH));
    for value in values {
        request = request.header("authorization", *value);
    }
    request.send().await.unwrap()
}

async fn refused(response: reqwest::Response) {
    assert_eq!(
        response
            .headers()
            .get("www-authenticate")
            .and_then(|value| value.to_str().ok()),
        Some("Bearer")
    );
    let body = error_answer(response, 401, "invalid_api_key").await;
    assert_eq!(body["error"]["type"], "authentication_error");
    assert!(body["error"]["param"].is_null());
    assert!(!body.to_string().contains(KEY), "{body}");
}

#[tokio::test]
async fn a_request_without_a_key_is_refused() {
    let server = Running::start(&config("")).await;

    refused(with_authorization(&server, &[]).await).await;

    server.stop().await.unwrap();
}

#[tokio::test]
async fn a_wrong_key_is_refused_however_close_it_is() {
    let server = Running::start(&config("")).await;
    let (body, last) = KEY.split_at(KEY.len() - 1);
    let other_last = if last == "9" { "8" } else { "9" };
    let wrong = [
        "Bearer zq-someone-else".to_owned(),
        format!("Bearer {body}{other_last}"),
        format!("Bearer {body}"),
        format!("Bearer {KEY}0"),
        format!("Bearer {}", KEY.to_uppercase()),
    ];

    for value in &wrong {
        refused(with_authorization(&server, &[value]).await).await;
    }

    server.stop().await.unwrap();
}

#[tokio::test]
async fn a_key_sent_another_way_is_refused() {
    let server = Running::start(&config("")).await;
    let ways = [
        format!("Basic {KEY}"),
        format!("Token {KEY}"),
        KEY.to_owned(),
        format!("Bearer  {KEY}"),
        format!("Bearer\t{KEY}"),
        format!("Bearer:{KEY}"),
        format!("Bearer{KEY}"),
        "Bearer".to_owned(),
        "Bearer ".to_owned(),
    ];

    for value in &ways {
        refused(with_authorization(&server, &[value]).await).await;
    }
    // The key sent twice is not one key.
    let twice = format!("Bearer {KEY}");
    refused(with_authorization(&server, &[&twice, &twice]).await).await;

    server.stop().await.unwrap();
}

#[tokio::test]
async fn the_key_is_taken_with_the_scheme_in_any_case() {
    let server = Running::start(&config("")).await;

    for scheme in ["Bearer", "bearer", "BEARER", "bEaReR"] {
        let value = format!("{scheme} {KEY}");
        let response = with_authorization(&server, &[&value]).await;
        error_answer(response, 404, "not_found").await;
    }

    server.stop().await.unwrap();
}

#[tokio::test]
async fn with_authentication_off_no_key_is_asked() {
    let text = "[server]\nlisten = \"127.0.0.1:0\"\n[server.auth]\nenabled = false\n";
    let server = Running::start(text).await;

    let response = with_authorization(&server, &[]).await;
    error_answer(response, 404, "not_found").await;

    server.stop().await.unwrap();
}
