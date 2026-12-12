//! The HTTP client constructor: it never panics for want of a crypto provider.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use speakmux_core::speech::{ErrorKind, http_client, http_client_from};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
fn building_a_client_twice_succeeds() {
    http_client().unwrap();
    http_client().unwrap();
}

#[test]
fn a_builder_that_cannot_build_gives_a_transport_error_without_its_settings() {
    let builder = reqwest::Client::builder().user_agent("agent\nsecret-setting");

    let error = http_client_from(builder).unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Transport);
    assert!(error.is_retryable());
    assert_eq!(error.to_string(), "the HTTP client could not be built");
}

#[tokio::test]
async fn a_client_reaches_a_local_server() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ping"))
        .respond_with(ResponseTemplate::new(200).set_body_string("pong"))
        .mount(&server)
        .await;

    let response = http_client()
        .unwrap()
        .get(format!("{}/ping", server.uri()))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.text().await.unwrap(), "pong");
}

#[tokio::test]
async fn a_configured_builder_keeps_its_settings() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_millis(500)))
        .mount(&server)
        .await;

    let builder = reqwest::Client::builder().timeout(Duration::from_millis(50));
    let error = http_client_from(builder)
        .unwrap()
        .get(server.uri())
        .send()
        .await
        .unwrap_err();

    assert!(error.is_timeout(), "{error:?}");
}
