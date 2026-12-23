//! Which requests the admin API takes as coming from this computer while
//! `allow_remote` is off, and that it takes the others when it is on.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use serde_json::json;
use server_common::{WithAdmin, browser, client, config, env, error_answer};

const PASSWORD: &str = "correct horse battery staple";

/// A started server with the admin API and `extra` in its configuration.
async fn started(extra: &str) -> WithAdmin {
    WithAdmin::start(&config(extra), &env(&[])).await
}

/// Headers that only a request through a proxy has. The tests connect from
/// a loopback address, as a proxy on the same computer does.
const PROXIED: &[(&str, &str)] = &[
    ("forwarded", "for=203.0.113.7;proto=https"),
    ("x-forwarded-for", "203.0.113.7"),
    ("x-forwarded-host", "voice.example.com"),
    ("x-forwarded-proto", "https"),
    ("x-forwarded-port", "443"),
    ("x-real-ip", "203.0.113.7"),
    ("via", "1.1 proxy"),
    ("cf-connecting-ip", "203.0.113.7"),
    ("host", "voice.example.com"),
    ("host", "192.168.1.20:8080"),
    ("origin", "https://voice.example.com"),
];

#[tokio::test]
async fn a_request_through_a_proxy_is_refused_even_from_a_loopback_address() {
    let admin = started("").await;
    let code = admin.code.clone().unwrap();
    let body = json!({ "code": code, "password": PASSWORD });
    for (name, value) in PROXIED {
        let read = client()
            .get(admin.url("/session"))
            .header(*name, *value)
            .send()
            .await
            .unwrap();
        error_answer(read, 403, "admin_not_local").await;
        let change = browser()
            .post(admin.url("/setup"))
            .header(*name, *value)
            .json(&body)
            .send()
            .await
            .unwrap();
        error_answer(change, 403, "admin_not_local").await;
    }

    let direct = browser()
        .post(admin.url("/setup"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(direct.status(), 204, "nothing was set by the others");
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_request_that_names_this_computer_is_answered() {
    let admin = started("").await;
    let port = admin.server.addr.port();
    for host in ["127.0.0.1", "localhost", "[::1]"] {
        let response = client()
            .get(admin.url("/session"))
            .header("host", format!("{host}:{port}"))
            // The development server of the page has a port of its own.
            .header("origin", "http://localhost:5173")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{host}");
    }
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_public_api_is_answered_through_a_proxy() {
    let admin = started("").await;
    let response = client()
        .get(admin.server.url("/v1/models"))
        .header("host", "voice.example.com")
        .header("x-forwarded-for", "203.0.113.7")
        .bearer_auth(server_common::KEY)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn with_allow_remote_the_page_works_through_a_proxy() {
    let admin = started("[admin]\nallow_remote = true\n").await;
    let code = admin.code.clone().unwrap();
    for (name, value) in PROXIED {
        let read = client()
            .get(admin.url("/session"))
            .header(*name, *value)
            .send()
            .await
            .unwrap();
        assert_eq!(read.status(), 200, "{name}: {value}");
    }

    let set_up = client()
        .post(admin.url("/setup"))
        .header("host", "voice.example.com")
        .header("origin", "https://voice.example.com")
        .header("x-forwarded-for", "203.0.113.7")
        .header("x-forwarded-proto", "https")
        .header("x-speakmux-request", "1")
        .json(&json!({ "code": code, "password": PASSWORD }))
        .send()
        .await
        .unwrap();

    assert_eq!(set_up.status(), 204);
    let cookie = set_up.headers().get("set-cookie").unwrap();
    assert!(cookie.to_str().unwrap().contains("; Secure"), "{cookie:?}");
    admin.server.stop().await.unwrap();
}
