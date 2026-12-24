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

/// The statuses that repeat a request, body and headers included, or turn it
/// into a `GET`.
const REDIRECTS: [u16; 5] = [301, 302, 303, 307, 308];

#[tokio::test]
async fn a_redirect_to_another_server_is_not_followed_so_no_key_leaves_with_it() {
    let other = MockServer::start().await;
    let server = MockServer::start().await;
    for status in REDIRECTS {
        let to = format!("{}/taken", other.uri());
        Mock::given(path(format!("/{status}")))
            .respond_with(ResponseTemplate::new(status).insert_header("location", to.as_str()))
            .mount(&server)
            .await;

        let answer = http_client()
            .unwrap()
            .post(format!("{}/{status}", server.uri()))
            .header("x-goog-api-key", "zq-key")
            .send()
            .await
            .unwrap();

        assert_eq!(answer.status().as_u16(), status);
    }
    assert!(other.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_redirect_within_one_server_is_followed_and_not_without_end() {
    let server = MockServer::start().await;
    Mock::given(path("/old"))
        .respond_with(ResponseTemplate::new(307).insert_header("location", "/new"))
        .mount(&server)
        .await;
    Mock::given(path("/new"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    Mock::given(path("/round"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/round"))
        .expect(11)
        .mount(&server)
        .await;
    let client = http_client().unwrap();

    let answer = client.get(format!("{}/old", server.uri())).send().await;
    assert_eq!(answer.unwrap().status().as_u16(), 200);

    let error = client.get(format!("{}/round", server.uri())).send().await;
    assert!(error.unwrap_err().is_redirect());
}
