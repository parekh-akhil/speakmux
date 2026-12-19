//! The web page: which requests it answers, without a key, with its
//! security headers; and the check of the host while authentication is off.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use server_common::{KEY, Running, client, config, error_answer};
use speakmux_server::web::built;

const BROWSER: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

/// Asserts that `response` is the page: HTML with the security headers.
async fn is_page(response: reqwest::Response) {
    assert_eq!(response.status(), 200);
    let headers = response.headers().clone();
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    assert!(header("content-type").unwrap().starts_with("text/html"));
    let policy = header("content-security-policy").unwrap();
    assert!(policy.contains("default-src 'none'"), "{policy}");
    assert!(policy.contains("script-src 'self'"), "{policy}");
    assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
    assert_eq!(header("x-content-type-options").as_deref(), Some("nosniff"));
    assert_eq!(header("referrer-policy").as_deref(), Some("no-referrer"));
    assert_eq!(
        header("cross-origin-opener-policy").as_deref(),
        Some("same-origin")
    );
    assert_eq!(header("cache-control").as_deref(), Some("no-cache"));
    assert!(
        header("permissions-policy")
            .unwrap()
            .contains("microphone=(self)")
    );
    let body = response.text().await.unwrap();
    if built() {
        assert!(body.contains("id=\"root\""), "{body}");
    } else {
        assert!(body.contains("has no web page"), "{body}");
    }
}

#[tokio::test]
async fn the_page_needs_no_key_and_carries_its_security_headers() {
    let server = Running::start(&config("")).await;

    is_page(client().get(server.url("/")).send().await.unwrap()).await;
    let opened = client()
        .get(server.url("/speak"))
        .header("accept", BROWSER)
        .send()
        .await;
    is_page(opened.unwrap()).await;

    server.stop().await.unwrap();
}

#[tokio::test]
async fn the_api_still_needs_a_key_and_a_mistyped_path_still_gets_its_error() {
    let server = Running::start(&config("")).await;

    // An API client's request outside `/v1` is not the page's.
    let response = client().get(server.url("/speak")).send().await.unwrap();
    error_answer(response, 401, "invalid_api_key").await;
    let response = client()
        .get(server.url("/v1/models"))
        .header("accept", BROWSER)
        .send()
        .await;
    error_answer(response.unwrap(), 401, "invalid_api_key").await;
    // A browser that posts outside `/v1` does not get the page either.
    let response = client()
        .post(server.url("/speak"))
        .header("accept", BROWSER)
        .send()
        .await;
    error_answer(response.unwrap(), 401, "invalid_api_key").await;
    let response = client()
        .get(server.url("/v2/zq-path"))
        .bearer_auth(KEY)
        .send()
        .await
        .unwrap();
    error_answer(response, 404, "not_found").await;

    server.stop().await.unwrap();
}

const OPEN: &str = "[server]\nlisten = \"127.0.0.1:0\"\n[server.auth]\nenabled = false\n";

#[tokio::test]
async fn without_authentication_only_this_computers_names_are_answered() {
    let server = Running::start(OPEN).await;
    let port = server.addr.port();

    for host in [
        format!("localhost:{port}"),
        format!("127.0.0.1:{port}"),
        "app.localhost".to_owned(),
    ] {
        let response = client()
            .get(server.url("/v1/models"))
            .header("host", host.as_str())
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{host}");
    }
    for host in ["attacker.example", "attacker.example:8080", "192.0.2.7"] {
        let response = client()
            .get(server.url("/v1/models"))
            .header("host", host)
            .send()
            .await
            .unwrap();
        let body = error_answer(response, 403, "forbidden_host").await;
        assert_eq!(body["error"]["type"], "permission_error");
        assert!(!body.to_string().contains("attacker"), "{body}");
    }
    // The page is checked too, and `/health` is not.
    let response = client()
        .get(server.url("/"))
        .header("host", "attacker.example")
        .send()
        .await;
    error_answer(response.unwrap(), 403, "forbidden_host").await;
    let health = client()
        .get(server.url("/health"))
        .header("host", "attacker.example")
        .send()
        .await;
    assert_eq!(health.unwrap().status(), 200);

    server.stop().await.unwrap();
}

#[tokio::test]
async fn without_authentication_a_request_from_another_site_is_refused() {
    let server = Running::start(OPEN).await;

    let response = client()
        .post(server.url("/v1/audio/transcriptions"))
        .header("sec-fetch-site", "cross-site")
        .body("zq-body")
        .send()
        .await
        .unwrap();
    error_answer(response, 403, "forbidden_host").await;
    let response = client()
        .get(server.url("/v1/models"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    server.stop().await.unwrap();
}
